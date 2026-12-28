use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use dockforge_core::{
    library::{is_sensitive_filename, reject_link},
    DockForgeError, Result,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{ensure_initialized, run_git, working_tree, WorkingTree};

const EXCLUDE: &str = ".git/info/exclude";

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IgnoreMode {
    Shared,
    Local,
    Unignore,
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
pub struct IgnorePlan {
    path: String,
    mode: IgnoreMode,
    file: String,
    source: Option<String>,
    pub(super) rules: Vec<String>,
    pub(super) sensitive: bool,
    version: String,
}

fn invalid(message: &str) -> DockForgeError {
    DockForgeError::InvalidInput(message.to_owned())
}

pub(super) fn project_path(dir: &Path, path: &str) -> Result<PathBuf> {
    if path.contains(['\\', ':'])
        || path.chars().any(char::is_control)
        || path
            .split('/')
            .any(|s| s.is_empty() || s.ends_with([' ', '.']) || s.eq_ignore_ascii_case(".git"))
    {
        return Err(invalid("无效的项目路径"));
    }
    let mut target = dir.to_path_buf();
    for part in path.split('/') {
        target.push(part);
        reject_link(&target)?;
        if target.is_dir() && target.join(".git").try_exists()? {
            return Err(invalid("请在嵌套仓库内管理这个文件"));
        }
    }
    if target.try_exists()? && !target.canonicalize()?.starts_with(dir.canonicalize()?) {
        return Err(invalid("路径超出了项目根目录"));
    }
    Ok(target)
}

fn ignored(tree: &WorkingTree, path: &str) -> bool {
    tree.ignored
        .iter()
        .any(|p| p.trim_end_matches('/') == path || (p.ends_with('/') && path.starts_with(p)))
}

fn literal(path: &str) -> String {
    let mut pattern = String::from("/");
    for ch in path.chars() {
        if matches!(ch, '*' | '?' | '[' | ']') {
            pattern.push('\\');
        }
        pattern.push(ch);
    }
    pattern
}

fn rules_file(dir: &Path, file: &str) -> Result<PathBuf> {
    let mut target = dir.to_path_buf();
    for part in file.split('/') {
        target.push(part);
        reject_link(&target)?;
    }
    Ok(target)
}

fn read_rules(file: &Path) -> Result<Option<String>> {
    match fs::read_to_string(file) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn version(data: Option<&str>) -> String {
    data.map(|s| hex::encode(Sha256::digest(s.as_bytes())))
        .unwrap_or_default()
}

pub async fn ignore_plan(dir: &Path, path: &str, mode: IgnoreMode) -> Result<IgnorePlan> {
    ensure_initialized(dir)?;
    let path = path.trim_end_matches('/');
    let target = project_path(dir, path)?;
    let name = path.rsplit('/').next().unwrap_or_default();
    if name.eq_ignore_ascii_case(".gitignore") || !(target.is_file() || target.is_dir()) {
        return Err(invalid("请选择普通文件或目录"));
    }
    let tree = working_tree(dir).await?;
    let removing = mode == IgnoreMode::Unignore;
    if tree.has_conflicts || ignored(&tree, path) != removing {
        return Err(invalid("忽略状态已变化或仓库存在冲突，请刷新后重试"));
    }
    if target.is_file()
        && !removing
        && !tree
            .changes
            .iter()
            .any(|c| c.path == path && (c.status == "?" || c.untracking))
    {
        return Err(invalid("已跟踪文件需要先取消跟踪"));
    }

    // 规则文件只能从当前仓库的祖先目录或本地 exclude 中选择。
    let mut file = ".gitignore".to_owned();
    let mut base = "";
    let mut rules = Vec::new();
    let mut source = None;
    if removing {
        let reason = run_git(
            dir,
            &[
                "-c",
                "core.quotePath=false",
                "check-ignore",
                "-v",
                "--no-index",
                "--",
                path,
            ],
            None,
            None,
        )
        .await?;
        source = reason.split_once('\t').map(|(rule, _)| rule.to_owned());
    }
    let local = mode == IgnoreMode::Local
        || source
            .as_ref()
            .is_some_and(|s| s.starts_with(".git/info/exclude:"));
    if local {
        file = EXCLUDE.to_owned();
    }
    for (slash, _) in path.match_indices('/') {
        let parent = &path[..slash];
        if removing && ignored(&tree, parent) {
            // Git 不会遍历已忽略目录。逐层放行父目录后重新屏蔽其他子项。
            let prefix = literal(&parent[base.len()..]);
            rules.push(format!("!{prefix}/"));
            rules.push(format!("{prefix}/*"));
        } else if !local {
            let candidate = format!("{parent}/.gitignore");
            if rules_file(dir, &candidate)?.is_file() {
                base = &path[..=slash];
                file = candidate;
            }
        }
    }
    let mut entry = literal(&path[base.len()..]);
    if target.is_dir() {
        entry.push('/');
    }
    if removing {
        entry.insert(0, '!');
    }
    rules.push(entry);
    let data = read_rules(&rules_file(dir, &file)?)?;
    Ok(IgnorePlan {
        path: path.to_owned(),
        mode,
        file,
        source,
        rules,
        sensitive: is_sensitive_filename(name),
        version: version(data.as_deref()),
    })
}

pub(super) fn write_text(file: &Path, data: &str) -> Result<()> {
    let parent = file.parent().ok_or_else(|| invalid("无效的文件目录"))?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    if let Ok(meta) = fs::metadata(file) {
        temp.as_file().set_permissions(meta.permissions())?;
    }
    temp.write_all(data.as_bytes())?;
    temp.persist(file).map_err(|e| e.error)?;
    Ok(())
}

pub(super) async fn apply(dir: &Path, plan: IgnorePlan) -> Result<()> {
    if ignore_plan(dir, &plan.path, plan.mode).await? != plan {
        return Err(invalid("忽略规则已变化，请重新预览"));
    }
    let file = rules_file(dir, &plan.file)?;
    let original = read_rules(&file)?;
    if version(original.as_deref()) != plan.version {
        return Err(invalid("忽略规则已变化，请重新预览"));
    }
    let before = original.as_deref().unwrap_or_default();
    let eol = if before.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut next = before.to_owned();
    let desired = plan.mode != IgnoreMode::Unignore;
    let entry = plan.rules.last().expect("validated nonempty plan");
    let opposite = if desired {
        format!("!{entry}")
    } else {
        entry[1..].to_owned()
    };
    // 连续忽略 / 取消忽略时优先撤回末尾的精确规则，避免反复追加。
    let undo = plan.rules.len() == 1 && before.lines().next_back() == Some(opposite.as_str());
    if undo {
        next.truncate(before.trim_end_matches(['\r', '\n']).len() - opposite.len());
    }
    for remove_only in [true, false] {
        if remove_only && !undo {
            continue;
        }
        if !remove_only {
            if !next.is_empty() && !next.ends_with('\n') {
                next.push_str(eol);
            }
            next.push_str(&plan.rules.join(eol));
            next.push_str(eol);
        }
        write_text(&file, &next)?;
        let result = working_tree(dir).await;
        if result
            .as_ref()
            .is_ok_and(|t| ignored(t, &plan.path) == desired)
        {
            return Ok(());
        }
        if read_rules(&file)?.as_deref() != Some(next.as_str()) {
            return Err(invalid("忽略文件被外部修改，请刷新后检查"));
        }
        if original.is_some() {
            write_text(&file, before)?;
        } else {
            fs::remove_file(&file)?;
        }
        result?;
    }
    Err(invalid(
        "规则未生效，已恢复原文件。请检查更高优先级的 .gitignore 规则",
    ))
}

pub(super) async fn force_add(dir: &Path, path: &str, was_ignored: bool) -> Result<()> {
    let target = project_path(dir, path)?;
    let tree = working_tree(dir).await?;
    let protected = tree
        .changes
        .iter()
        .any(|f| f.path == path && f.sensitive && (f.status == "?" || f.untracking));
    if !target.is_file()
        || tree.has_conflicts
        || ignored(&tree, path) != was_ignored
        || !(was_ignored || protected)
    {
        return Err(invalid("文件状态已变化，请重新确认要添加的文件"));
    }
    let mut args = vec!["--literal-pathspecs", "add"];
    if was_ignored {
        args.push("--force");
    }
    args.extend(["--", path]);
    run_git(dir, &args, None, None).await?;
    Ok(())
}
