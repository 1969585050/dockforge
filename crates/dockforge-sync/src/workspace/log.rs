use std::path::Path;

use dockforge_core::{DockForgeError, Result};
use regex::RegexBuilder;
use serde::{Deserialize, Serialize};

use super::{ensure_initialized, run_git};

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LogQuery {
    reference: String,
    path: String,
    author: String,
    days: u16,
    text: String,
    regex: bool,
    match_case: bool,
    offset: usize,
}

#[derive(Serialize)]
pub struct LogPage {
    pub(super) rows: Vec<LogEntry>,
    pub(super) next: Option<usize>,
}

#[derive(Serialize)]
pub(super) struct LogEntry {
    pub(super) hash: String,
    pub(super) parents: Vec<String>,
    author: String,
    email: String,
    date: String,
    refs: String,
    pub(super) subject: String,
    body: String,
}

// 只接受完整引用名。分支浏览不检出文件，也不把搜索内容解释为 Git 选项或修订表达式。
async fn check_reference(dir: &Path, name: &str) -> Result<()> {
    if name.is_empty() || name == "HEAD" {
        return Ok(());
    }
    if ["refs/heads/", "refs/remotes/", "refs/tags/"]
        .iter()
        .any(|prefix| name.starts_with(prefix))
        && run_git(dir, &["check-ref-format", name], None, None)
            .await
            .is_ok()
    {
        return Ok(());
    }
    Err(DockForgeError::InvalidInput("请选择分支或标签".into()))
}

pub async fn log_page(dir: &Path, query: LogQuery) -> Result<LogPage> {
    ensure_initialized(dir)?;
    check_reference(dir, &query.reference).await?;
    let pattern = if query.regex {
        query.text
    } else {
        regex::escape(&query.text)
    };
    let filter = RegexBuilder::new(&pattern)
        .case_insensitive(!query.match_case)
        .size_limit(2 * 1024 * 1024)
        .build()
        .map_err(|_| DockForgeError::InvalidInput("正则表达式无效或过于复杂".into()))?;

    let mut args = vec![
        "--literal-pathspecs",
        "log",
        "--topo-order",
        "--no-color",
        "--no-show-signature",
        "--decorate=short",
        "-z",
        "--format=%H%x00%P%x00%an%x00%ae%x00%aI%x00%D%x00%s%x00%b",
    ];
    let author = format!("--author={}", query.author);
    let since = format!("--since-as-filter={} days ago", query.days);
    if !query.author.is_empty() {
        args.extend(["--fixed-strings", "--regexp-ignore-case", &author]);
    }
    if query.days > 0 {
        args.push(&since);
    }
    let has_head = run_git(
        dir,
        &["rev-parse", "--verify", "--quiet", "HEAD"],
        None,
        None,
    )
    .await
    .is_ok();
    if query.reference.is_empty() {
        args.extend(["--branches", "--remotes", "--tags"]);
        if has_head {
            args.push("HEAD");
        }
    } else if query.reference == "HEAD" && !has_head {
        return Ok(LogPage {
            rows: vec![],
            next: None,
        });
    } else {
        args.push(&query.reference);
    }

    // 分批读取，避免一次将整个仓库传给 WebView。游标计入未匹配的提交。
    let mut rows = Vec::new();
    let mut offset = query.offset;
    let batch = if pattern.is_empty() { 200 } else { 1000 };
    let limit = format!("--max-count={}", batch + 1);
    loop {
        let skip = format!("--skip={offset}");
        let mut command = args.clone();
        command.extend([&limit, &skip, "--"]);
        if !query.path.is_empty() {
            command.push(&query.path);
        }
        let output = run_git(dir, &command, None, None).await?;
        let mut fields = output.split_terminator('\0');
        for _ in 0..batch {
            let Some(hash) = fields.next() else {
                return Ok(LogPage { rows, next: None });
            };
            let mut field = || {
                fields
                    .next()
                    .ok_or_else(|| DockForgeError::Sync("提交记录不完整".into()))
            };
            let (parents, author, email, date, refs, subject, body) = (
                field()?,
                field()?,
                field()?,
                field()?,
                field()?,
                field()?,
                field()?,
            );
            if filter.is_match(subject) || filter.is_match(body) || filter.is_match(hash) {
                if rows.len() == 200 {
                    return Ok(LogPage {
                        rows,
                        next: Some(offset),
                    });
                }
                rows.push(LogEntry {
                    hash: hash.into(),
                    parents: parents.split_whitespace().map(String::from).collect(),
                    author: author.into(),
                    email: email.into(),
                    date: date.into(),
                    refs: refs.into(),
                    subject: subject.into(),
                    body: body.trim_end().into(),
                });
            }
            offset += 1;
        }
        if fields.next().is_none() {
            return Ok(LogPage { rows, next: None });
        }
        if rows.len() == 200 {
            return Ok(LogPage {
                rows,
                next: Some(offset),
            });
        }
    }
}
