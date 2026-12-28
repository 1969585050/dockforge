use std::{
    fs,
    path::{Path, PathBuf},
};

use dockforge_core::{DockForgeError, Result, SyncConfig};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{run_git, working_tree, GitSyncEngine, WorkingTree};

#[derive(Deserialize)]
#[serde(tag = "kind", content = "name", rename_all = "camelCase")]
enum Source {
    Local(String),
    Remote(String),
    Pull(String),
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum Method {
    FastForward,
    Merge,
    MergeCommit,
    Rebase,
}

#[derive(Deserialize)]
pub struct Integration {
    branch: String,
    head: Option<String>,
    source: Source,
    method: Method,
}

#[derive(Serialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub(super) enum Kind {
    Merge,
    Rebase,
    Conflict,
}

#[derive(Serialize)]
pub struct Operation {
    pub(super) kind: Kind,
    branch: Option<String>,
    commit: Option<String>,
    current: Option<usize>,
    total: Option<usize>,
    pub(super) token: String,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    Continue,
    Abort,
    Skip,
}

fn invalid(message: &str) -> DockForgeError {
    DockForgeError::InvalidInput(message.to_owned())
}

async fn git_dir(dir: &Path) -> Result<PathBuf> {
    let path = dir.join(".git");
    if path.is_dir() {
        return Ok(path);
    }
    Ok(PathBuf::from(
        run_git(dir, &["rev-parse", "--absolute-git-dir"], None, None)
            .await?
            .trim_end(),
    ))
}

fn rebase_dir(git: &Path) -> Option<PathBuf> {
    let merge = git.join("rebase-merge");
    if merge.is_dir() {
        return Some(merge);
    }
    let apply = git.join("rebase-apply");
    apply.join("rebasing").exists().then_some(apply)
}

pub(super) async fn in_progress(dir: &Path) -> Result<bool> {
    let git = git_dir(dir).await?;
    Ok(git.join("MERGE_HEAD").exists() || rebase_dir(&git).is_some())
}

fn metadata(dir: &Path, file: &str) -> Option<String> {
    let value = fs::read_to_string(dir.join(file)).ok()?;
    Some(value.trim().to_owned())
}

// 从 Git 自己的状态恢复进度，窗口关闭或变基短暂处于 detached HEAD 时仍可继续。
pub(super) async fn operation(dir: &Path, tree: &WorkingTree) -> Result<Option<Operation>> {
    let git = git_dir(dir).await?;
    let rebase = rebase_dir(&git);
    let merge = metadata(&git, "MERGE_HEAD");
    let mut branch = tree.branch.clone();
    let (mut current, mut total) = (None, None);
    let (kind, commit) = if let Some(path) = &rebase {
        branch = metadata(path, "head-name")
            .and_then(|s| s.strip_prefix("refs/heads/").map(str::to_owned));
        current = metadata(path, "msgnum")
            .or_else(|| metadata(path, "next"))
            .and_then(|s| s.parse().ok());
        total = metadata(path, "end")
            .or_else(|| metadata(path, "last"))
            .and_then(|s| s.parse().ok());
        (
            Kind::Rebase,
            metadata(&git, "REBASE_HEAD").or_else(|| metadata(path, "stopped-sha")),
        )
    } else if merge.is_some() {
        (Kind::Merge, merge)
    } else if tree.has_conflicts {
        (Kind::Conflict, None)
    } else {
        return Ok(None);
    };
    // 绑定当前步骤和索引，避免旧弹窗中止另一轮操作或跳过下一条提交。
    let stages = run_git(dir, &["ls-files", "--stage", "-z"], None, None).await?;
    let mut digest = Sha256::new();
    digest.update(format!(
        "{}:{branch:?}:{:?}:{commit:?}:{current:?}:{total:?}",
        kind as u8, tree.head
    ));
    digest.update(stages.as_bytes());
    let token = hex::encode(digest.finalize());
    Ok(Some(Operation {
        kind,
        branch,
        commit,
        current,
        total,
        token,
    }))
}

impl Integration {
    pub(super) async fn pull(dir: &Path, remote: String) -> Result<Self> {
        let tree = working_tree(dir).await?;
        Ok(Self {
            branch: tree.branch.ok_or_else(|| invalid("请先切换到本地分支"))?,
            head: tree.head,
            source: Source::Pull(remote),
            method: Method::FastForward,
        })
    }

    fn validate(&self, tree: &WorkingTree) -> Result<()> {
        if tree.branch.as_deref() != Some(self.branch.as_str())
            || tree.head != self.head
            || tree.has_conflicts
        {
            return Err(invalid("当前分支或提交已变化，请刷新后重试"));
        }
        if self.head.is_none()
            && !(self.method == Method::FastForward && matches!(self.source, Source::Pull(_)))
        {
            return Err(invalid("尚无提交时只能使用快进拉取"));
        }
        if self.method != Method::FastForward && tree.changes.iter().any(|c| c.status != "?") {
            return Err(invalid("合并或变基前，请先提交或回滚已跟踪文件的更改"));
        }
        Ok(())
    }

    pub(super) async fn start(
        self,
        engine: &GitSyncEngine,
        dir: &Path,
        config: &SyncConfig,
    ) -> Result<()> {
        let mut tree = working_tree(dir).await?;
        self.validate(&tree)?;
        let (target, label) = match &self.source {
            Source::Pull(remote) => {
                let fetched = engine.fetch_branch(dir, config, remote, &tree).await?;
                tree = working_tree(dir).await?;
                self.validate(&tree)?;
                fetched
            }
            Source::Local(name) | Source::Remote(name) => {
                let prefix = match &self.source {
                    Source::Local(_) if name == &self.branch => {
                        return Err(invalid("请选择其他分支"))
                    }
                    Source::Local(_) => "refs/heads/",
                    _ => "refs/remotes/",
                };
                let reference = format!("{prefix}{name}");
                run_git(dir, &["check-ref-format", &reference], None, None).await?;
                run_git(
                    dir,
                    &["show-ref", "--verify", "--quiet", &reference],
                    None,
                    None,
                )
                .await
                .map_err(|_| invalid("源分支不存在，请刷新或先提取远程分支"))?;
                (reference, name.clone())
            }
        };
        if self.method == Method::Rebase || self.head.is_none() {
            // 变基和首次拉取都会检出整个目标树，先保护本地配置。
            protect_local_files(dir, &target, &tree).await?;
        } else if self.method == Method::FastForward {
            // 用刚提取的提交判断分叉，避免依赖本地化的 Git 错误文本。
            let (ahead, behind) = super::branch_counts(dir, &target).await?;
            if ahead > 0 && behind > 0 {
                return Err(DockForgeError::Sync(format!(
                    "{} 与 {label} 已分叉，无法快进。请选择合并或变基。",
                    self.branch
                )));
            }
        }
        if self.method == Method::Rebase {
            run_sequence(
                dir,
                &["rebase", "--no-autostash", "--no-update-refs", &target],
                None,
            )
            .await
        } else {
            let flag = match self.method {
                Method::FastForward => "--ff-only",
                Method::MergeCommit => "--no-ff",
                _ => "--ff",
            };
            let mut args = vec![
                "merge",
                "--no-edit",
                "--no-autostash",
                "--no-overwrite-ignore",
                flag,
            ];
            let subject;
            if self.method != Method::FastForward {
                subject = format!("Merge {label} into {}", self.branch);
                args.extend(["-m", &subject]);
            }
            args.push(&target);
            run_sequence(dir, &args, None).await
        }
    }
}

async fn protect_local_files(dir: &Path, target: &str, tree: &WorkingTree) -> Result<()> {
    let paths = run_git(
        dir,
        &["ls-tree", "-r", "--name-only", "-z", target],
        None,
        None,
    )
    .await?;
    for path in paths.split_terminator('\0') {
        if tree
            .ignored
            .iter()
            .any(|local| path == local || (local.ends_with('/') && path.starts_with(local)))
            || tree
                .changes
                .iter()
                .any(|c| c.status == "?" && c.path == path)
        {
            return Err(invalid(&format!(
                "目标分支可能覆盖本地文件 {path}，请先备份并移出工作区"
            )));
        }
    }
    Ok(())
}

pub(super) async fn advance(dir: &Path, token: &str, step: Step) -> Result<()> {
    let tree = working_tree(dir).await?;
    let op = operation(dir, &tree)
        .await?
        .filter(|op| op.kind != Kind::Conflict && op.token == token)
        .ok_or_else(|| invalid("Git 操作已变化，请刷新后重试"))?;
    let command = if op.kind == Kind::Merge {
        "merge"
    } else {
        "rebase"
    };
    let option = match step {
        Step::Continue if tree.has_conflicts => return Err(invalid("请先解决并暂存所有冲突")),
        Step::Continue => "--continue",
        Step::Abort => "--abort",
        Step::Skip if op.kind == Kind::Rebase => "--skip",
        Step::Skip => return Err(invalid("只有变基才能跳过提交")),
    };
    run_sequence(dir, &[command, option], Some(token)).await
}

// Git 遇到未合并条目时以非零退出。在 UI 中进入冲突流程，其他错误照常上报。
async fn run_sequence(dir: &Path, args: &[&str], previous: Option<&str>) -> Result<()> {
    let env = [("GIT_EDITOR", "true"), ("GIT_MERGE_AUTOEDIT", "no")];
    match run_git(dir, args, None, Some(&env)).await {
        Ok(_) => Ok(()),
        Err(err) => {
            if !args.contains(&"--abort") && in_progress(dir).await? {
                let tree = working_tree(dir).await?;
                if tree.has_conflicts
                    && operation(dir, &tree)
                        .await?
                        .is_some_and(|op| Some(op.token.as_str()) != previous)
                {
                    return Ok(());
                }
            }
            Err(err)
        }
    }
}
