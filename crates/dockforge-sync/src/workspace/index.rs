use std::collections::HashMap;
use std::path::Path;

use dockforge_core::{library::is_sensitive_filename, DockForgeError, Result};
use serde::Deserialize;

use super::{
    checked_change, ignore::project_path, read_tree, run_git, validate_hash, Change, WorkingTree,
};

type Changes<'a> = HashMap<&'a str, &'a Change>;

fn index_changes(tree: &WorkingTree) -> Changes<'_> {
    // 倒序收集，重复路径沿用原来的首次匹配语义。
    tree.changes
        .iter()
        .rev()
        .map(|f| (f.path.as_str(), f))
        .collect()
}

fn validate_file(dir: &Path, path: &str) -> Result<()> {
    if is_sensitive_filename(path.rsplit('/').next().unwrap_or_default())
        || !project_path(dir, path)?.is_file()
    {
        return Err(DockForgeError::SecurityViolation(
            "只能操作项目内的普通非敏感文件".into(),
        ));
    }
    Ok(())
}

pub(super) async fn track(dir: &Path, paths: &[String]) -> Result<()> {
    if paths.is_empty() {
        return Err(DockForgeError::InvalidInput("请选择要跟踪的文件".into()));
    }
    let tree = read_tree(dir, false, None).await?;
    let changes = index_changes(&tree);
    let mut args = vec!["--literal-pathspecs", "add", "--"];
    for path in paths {
        let change = checked_change(changes.get(path.as_str()).copied(), false)?;
        if change.status != "?" && !change.untracking {
            return Err(DockForgeError::InvalidInput(format!("{path} 已在跟踪中")));
        }
        validate_file(dir, path)?;
        args.push(path);
    }
    run_git(dir, &args, None, None).await?;
    Ok(())
}

pub(super) async fn untrack(dir: &Path, path: &str) -> Result<()> {
    if !project_path(dir, path)?.is_file() {
        return Err(DockForgeError::InvalidInput("请选择单个文件".into()));
    }
    let tree = read_tree(dir, false, None).await?;
    if tree.has_conflicts {
        return Err(DockForgeError::InvalidInput("请先解决冲突".into()));
    }
    if tree
        .changes
        .iter()
        .any(|f| f.path == path && f.status.starts_with('A'))
    {
        // 新文件可能已在首次添加后编辑过。仅撤销该路径的暂存。
        run_git(
            dir,
            &["--literal-pathspecs", "reset", "-q", "--", path],
            None,
            None,
        )
        .await?;
    } else {
        run_git(
            dir,
            &["--literal-pathspecs", "rm", "--cached", "--", path],
            None,
            None,
        )
        .await?;
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct SelectedFile {
    pub(super) path: String,
    pub(super) status: String,
    #[serde(default)]
    pub(super) untracking: bool,
    #[serde(default)]
    pub(super) confirmed: bool,
}

impl SelectedFile {
    // 提交和回滚都依据用户勾选时看到的状态，不能把修改误当成删除。
    fn verify(&self, changes: &Changes<'_>, allow_sensitive: bool) -> Result<()> {
        let current = checked_change(changes.get(self.path.as_str()).copied(), allow_sensitive)?;
        if current.status != self.status || current.untracking != self.untracking {
            return Err(DockForgeError::InvalidInput(format!(
                "{} 状态已变化，请刷新后重新选择",
                self.path
            )));
        }
        Ok(())
    }
}

pub(super) async fn rollback(dir: &Path, head: Option<&str>, files: &[SelectedFile]) -> Result<()> {
    let tree = read_tree(dir, false, None).await?;
    if files.is_empty() || tree.has_conflicts || head != tree.head.as_deref() {
        return Err(DockForgeError::InvalidInput(
            "请刷新并重新选择要回滚的文件".into(),
        ));
    }
    let mut index_only = Vec::new();
    let mut restore = Vec::new();
    let changes = index_changes(&tree);
    for file in files {
        file.verify(&changes, file.untracking || file.status.starts_with('A'))?;
        if file.status == "?" {
            return Err(DockForgeError::InvalidInput("未跟踪文件不能回滚".into()));
        }
        // 撤回新增及取消跟踪只改索引，不能覆盖当前磁盘文件。
        if file.untracking || file.status.starts_with('A') {
            index_only.push(file.path.as_str());
        } else {
            restore.push(file.path.as_str());
        }
    }
    if !index_only.is_empty() {
        let mut args = vec!["--literal-pathspecs", "reset", "-q", "--"];
        args.extend(index_only);
        run_git(dir, &args, None, None).await?;
    }
    if !restore.is_empty() {
        let mut args = vec![
            "--literal-pathspecs",
            "restore",
            "--source=HEAD",
            "--staged",
            "--worktree",
            "--",
        ];
        args.extend(restore);
        run_git(dir, &args, None, None).await?;
    }
    Ok(())
}

pub(super) async fn commit(
    dir: &Path,
    files: &[SelectedFile],
    message: &str,
    amend: Option<&str>,
) -> Result<()> {
    let tree = read_tree(dir, false, None).await?;
    if (files.is_empty() && amend.is_none()) || message.is_empty() || tree.has_conflicts {
        return Err(DockForgeError::InvalidInput(
            "请选择文件、填写提交信息并解决所有冲突".into(),
        ));
    }
    let mut command = vec!["--literal-pathspecs", "commit"];
    if let Some(head) = amend {
        if tree.head.as_deref() != Some(head) {
            return Err(DockForgeError::InvalidInput(
                "上次提交已变化，请重新选择修正提交".into(),
            ));
        }
        command.push("--amend");
    }
    command.extend(["-m", message]);
    let mut regular = Vec::new();
    let mut untracked = Vec::new();
    let changes = index_changes(&tree);
    for file in files {
        file.verify(&changes, file.confirmed && file.status != "?")?;
        if file.status == "AD" {
            return Err(DockForgeError::InvalidInput(
                "新增文件已从磁盘删除，请先回滚暂存".into(),
            ));
        }
        if file.status == "?" {
            validate_file(dir, &file.path)?;
            untracked.push(file.path.as_str());
        }
        if !file.untracking {
            regular.push(file.path.as_str());
        }
    }
    // 勾选不写入索引。确认提交时只添加用户在未跟踪组里明确选择的文件。
    if !untracked.is_empty() {
        let mut add = vec!["--literal-pathspecs", "add", "--"];
        add.extend(untracked);
        run_git(dir, &add, None, None).await?;
    }
    if regular.len() == files.len() {
        command.extend(["--only", "--"]);
        command.extend(regular);
        run_git(dir, &command, None, None).await?;
        return Ok(());
    }

    // commit --only 会重新读取已取消跟踪的本地文件。用临时索引仅提交勾选的
    // 暂存记录，保留取消跟踪产生的删除和其他文件原有的暂存状态。
    if !regular.is_empty() {
        let mut args = vec!["--literal-pathspecs", "add", "-u", "--"];
        args.extend(regular);
        run_git(dir, &args, None, None).await?;
    }
    let snapshot = run_git(dir, &["write-tree"], None, None).await?;
    let tmp = tempfile::tempdir()?;
    let index = tmp.path().join("index");
    let index = index
        .to_str()
        .ok_or_else(|| DockForgeError::InvalidInput("临时索引路径无效".into()))?;
    let env = [("GIT_INDEX_FILE", index)];
    run_git(dir, &["read-tree", "HEAD"], None, Some(&env)).await?;
    let mut args = vec![
        "--literal-pathspecs",
        "restore",
        "--staged",
        "--source",
        snapshot.trim(),
        "--",
    ];
    args.extend(files.iter().map(|file| file.path.as_str()));
    run_git(dir, &args, None, Some(&env)).await?;
    run_git(dir, &command, None, Some(&env)).await?;
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResetMode {
    Soft,
    Mixed,
    Hard,
    Keep,
}

pub(super) async fn reset(
    dir: &Path,
    branch: &str,
    head: &str,
    commit: &str,
    mode: ResetMode,
) -> Result<()> {
    validate_hash(head)?;
    validate_hash(commit)?;
    let tree = read_tree(dir, false, None).await?;
    if tree.branch.as_deref() != Some(branch) || tree.head.as_deref() != Some(head) {
        return Err(DockForgeError::InvalidInput(
            "当前分支或最新提交已变化，请刷新 Git 日志".into(),
        ));
    }
    run_git(
        dir,
        &["merge-base", "--is-ancestor", commit, head],
        None,
        None,
    )
    .await
    .map_err(|_| DockForgeError::InvalidInput("请选择当前分支历史中的提交".into()))?;
    let flag = match mode {
        ResetMode::Soft => "--soft",
        ResetMode::Mixed => "--mixed",
        ResetMode::Hard => "--hard",
        ResetMode::Keep => "--keep",
    };
    run_git(dir, &["reset", flag, commit, "--"], None, None).await?;
    Ok(())
}
