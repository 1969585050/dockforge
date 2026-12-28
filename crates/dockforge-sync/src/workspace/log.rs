use std::path::Path;

use dockforge_core::{DockForgeError, Result};
use regex::RegexBuilder;
use serde::{Deserialize, Serialize};

use super::{ensure_initialized, run_git};
use crate::git_sync::stream_git;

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

    // 一页只启动一次 log。游标计入未匹配的提交，但不消耗下一页的首个匹配项。
    let skip = format!("--skip={}", query.offset);
    if pattern.is_empty() {
        args.push("--max-count=201");
    }
    args.extend([skip.as_str(), "--"]);
    if !query.path.is_empty() {
        args.push(&query.path);
    }
    let mut rows = Vec::new();
    let mut offset = query.offset;
    let mut next = None;
    let mut fields: [String; 8] = Default::default();
    let mut index = 0;
    stream_git(dir, &args, 0, |bytes| {
        let value = bytes.strip_suffix(&[0]).ok_or_else(incomplete)?;
        fields[index].clear();
        fields[index].push_str(&String::from_utf8_lossy(value));
        index += 1;
        if index < fields.len() {
            return Ok(true);
        }
        index = 0;
        let [hash, _, _, _, _, _, subject, body] = &fields;
        if pattern.is_empty()
            || filter.is_match(subject)
            || filter.is_match(body)
            || filter.is_match(hash)
        {
            if rows.len() == 200 {
                next = Some(offset);
                return Ok(false);
            }
            let [hash, parents, author, email, date, refs, subject, mut body] =
                std::mem::take(&mut fields);
            body.truncate(body.trim_end().len());
            rows.push(LogEntry {
                hash,
                parents: parents.split_whitespace().map(String::from).collect(),
                author,
                email,
                date,
                refs,
                subject,
                body,
            });
        }
        offset += 1;
        Ok(true)
    })
    .await?;
    if index != 0 {
        return Err(incomplete());
    }
    Ok(LogPage { rows, next })
}

fn incomplete() -> DockForgeError {
    DockForgeError::Sync("提交记录不完整".into())
}
