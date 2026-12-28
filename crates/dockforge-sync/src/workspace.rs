use std::collections::HashSet;
use std::fs;
use std::path::Path;

use dockforge_core::{
    ensure_library_gitignore, library::is_sensitive_filename, DockForgeError, Result, SyncConfig,
};
use serde::{Deserialize, Serialize};

use crate::git_sync::{ensure_initialized, run_git, GitSyncEngine};

mod conflict;
mod ignore;
mod index;
mod integration;
mod log;
mod remote;
mod squash;
pub use conflict::{conflict_file, ConflictFile, Resolution};
pub use ignore::{ignore_plan, IgnoreMode, IgnorePlan};
pub use index::{ResetMode, SelectedFile};
pub use integration::{Integration, Operation, Step};
pub use log::{log_page, LogPage, LogQuery};
#[cfg(test)]
mod workflow_tests;
pub use remote::{PushPreview, PushTarget, Remote, TagMode};

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitOverview {
    initialized: bool,
    remotes: Vec<Remote>,
    default_remote: Option<String>,
    branches: Vec<String>,
    remote_branches: Vec<String>,
    tags: Vec<String>,
    operation: Option<Operation>,
    last_message: Option<String>,
    #[serde(flatten)]
    tree: WorkingTree,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WorkingTree {
    pub branch: Option<String>,
    head: Option<String>,
    upstream: Option<String>,
    pub ahead: usize,
    pub behind: usize,
    pub has_conflicts: bool,
    pub changes: Vec<Change>,
    // 在项目树和可选的忽略分组中显示，不计入更改数量。
    ignored: Vec<String>,
}

#[derive(Serialize)]
pub struct Change {
    pub path: String,
    status: String,
    sensitive: bool,
    untracking: bool,
}

impl Change {
    fn new(path: &str, status: &str) -> Self {
        Self {
            path: path.to_owned(),
            status: status.replace('.', ""),
            sensitive: is_sensitive_filename(path.rsplit('/').next().unwrap_or_default()),
            untracking: false,
        }
    }
}

#[derive(Serialize)]
pub struct Commit {
    hash: String,
    author: String,
    date: String,
    subject: String,
    refs: String,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum GitAction {
    Init,
    Integrate(Integration),
    Resolve(Resolution),
    Sequence {
        token: String,
        step: Step,
    },
    Track {
        paths: Vec<String>,
    },
    Ignore {
        plan: IgnorePlan,
    },
    ForceAdd {
        path: String,
        ignored: bool,
        confirmed: bool,
    },
    Untrack {
        path: String,
    },
    Rollback {
        head: Option<String>,
        files: Vec<SelectedFile>,
    },
    Reset {
        branch: String,
        head: String,
        commit: String,
        mode: ResetMode,
    },
    Squash {
        branch: String,
        head: String,
        commits: Vec<String>,
        message: String,
    },
    Commit {
        message: String,
        files: Vec<SelectedFile>,
        amend: Option<String>,
    },
    Checkout {
        revision: String,
    },
    Worktree {
        branch: String,
        head: String,
        directory: String,
    },
    Switch {
        branch: String,
        create: bool,
        tracking: Option<String>,
        start: Option<String>,
    },
    Remote {
        name: String,
        url: String,
        previous: Option<String>,
    },
    RemoveRemote {
        name: String,
    },
    Fetch {
        remote: String,
        #[serde(default)]
        background: bool,
    },
    Pull {
        remote: String,
    },
    Push {
        target: PushTarget,
        tags: TagMode,
        #[serde(default)]
        confirmed: bool,
    },
}

pub(crate) async fn working_tree(dir: &Path) -> Result<WorkingTree> {
    read_tree(dir, true, None).await
}

async fn read_tree(dir: &Path, ignored: bool, path: Option<&str>) -> Result<WorkingTree> {
    // NUL 分隔保留空格和非 ASCII 文件名。重命名按删除和新增展示。
    let mut args = vec![
        "--literal-pathspecs",
        "status",
        "--porcelain=v2",
        "-z",
        "--no-renames",
        "-uall",
    ];
    if ignored {
        args.push("--ignored=matching");
    }
    if let Some(path) = path {
        args.extend(["--", path]);
    } else {
        args.push("--branch");
    }
    let output = run_git(dir, &args, None, Some(&[("GIT_OPTIONAL_LOCKS", "0")])).await?;
    let mut tree = WorkingTree::default();
    let mut removed = HashSet::new();
    for entry in output.split_terminator('\0') {
        if let Some(id) = entry.strip_prefix("# branch.oid ") {
            if id != "(initial)" {
                tree.head = Some(id.to_owned());
            }
        } else if let Some(head) = entry.strip_prefix("# branch.head ") {
            if head != "(detached)" {
                tree.branch = Some(head.to_owned());
            }
        } else if let Some(upstream) = entry.strip_prefix("# branch.upstream ") {
            tree.upstream = Some(upstream.to_owned());
        } else if let Some(ab) = entry.strip_prefix("# branch.ab ") {
            if let Some((ahead, behind)) = ab.split_once(" -") {
                tree.ahead = ahead.parse().unwrap_or_default();
                tree.behind = behind.parse().unwrap_or_default();
            }
        } else if let Some(path) = entry.strip_prefix("! ") {
            tree.ignored.push(path.to_owned());
        } else {
            let (status, path) = if let Some(path) = entry.strip_prefix("? ") {
                ("?", path)
            } else if entry.starts_with("1 ") {
                (
                    &entry[2..4],
                    entry.splitn(9, ' ').last().unwrap_or_default(),
                )
            } else if entry.starts_with("u ") {
                tree.has_conflicts = true;
                ("U", entry.splitn(11, ' ').last().unwrap_or_default())
            } else {
                continue;
            };
            let mut change = Change::new(path, status);
            if status == "D." && dir.join(path).is_file() {
                change.untracking = true;
                removed.insert(path);
            }
            tree.changes.push(change);
        }
    }
    // rm --cached 同时产生暂存删除和同路径的本地文件，只显示一次。
    tree.changes
        .retain(|c| c.status != "?" || !removed.contains(c.path.as_str()));
    Ok(tree)
}

async fn branch_counts(dir: &Path, target: &str) -> Result<(usize, usize)> {
    let range = format!("HEAD...{target}");
    let counts = run_git(
        dir,
        &["rev-list", "--left-right", "--count", &range, "--"],
        None,
        None,
    )
    .await?;
    counts
        .trim()
        .split_once('\t')
        .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))
        .ok_or_else(|| DockForgeError::Sync("无法读取分支提交数量".into()))
}

pub async fn overview(dir: &Path) -> Result<GitOverview> {
    if !dir.join(".git").exists() {
        run_git(dir, &["--version"], None, None).await?;
        return Ok(GitOverview::default());
    }
    let (tree, remotes, refs, last) = tokio::join!(
        working_tree(dir),
        remote::list(dir),
        run_git(
            dir,
            &[
                "for-each-ref",
                "--format=%(refname)%00%(symref)",
                "refs/heads",
                "refs/remotes",
                "refs/tags"
            ],
            None,
            None
        ),
        run_git(dir, &["log", "-1", "--format=%H%x00%B", "--"], None, None)
    );
    let mut tree = tree?;
    let last_message = last.ok().and_then(|log| {
        let (id, message) = log.split_once('\0')?;
        (tree.head.as_deref() == Some(id)).then(|| message.trim_end().to_owned())
    });
    let remotes = remotes?;
    let mut branches = Vec::new();
    let mut remote_branches = Vec::new();
    let mut tags = Vec::new();
    // origin/HEAD 等符号引用不是可以检出的独立分支。
    for reference in refs?.lines().filter_map(|line| line.strip_suffix('\0')) {
        if let Some(name) = reference.strip_prefix("refs/heads/") {
            branches.push(name.to_owned());
        } else if let Some(name) = reference.strip_prefix("refs/remotes/") {
            remote_branches.push(name.to_owned());
        } else if let Some(name) = reference.strip_prefix("refs/tags/") {
            tags.push(name.to_owned());
        }
    }
    let default_remote = remote::default_for(&remotes, &tree);
    // 有上游时直接采用 Git 的 branch.ab，包括本地与远程分支不同名的情况。
    if let (Some(name), Some(branch)) = (&default_remote, &tree.branch) {
        let tracking = format!("{name}/{branch}");
        if remote::tracked_branch(name, &tree).is_none() && branches.contains(branch) {
            (tree.ahead, tree.behind) =
                match branch_counts(dir, &format!("refs/remotes/{tracking}")).await {
                    Ok(counts) => counts,
                    Err(_) => {
                        let total =
                            run_git(dir, &["rev-list", "--count", "HEAD", "--"], None, None)
                                .await?;
                        (total.trim().parse().unwrap_or_default(), 0)
                    }
                };
        }
    }
    Ok(GitOverview {
        initialized: true,
        operation: integration::operation(dir, &tree).await?,
        remotes,
        default_remote,
        branches,
        remote_branches,
        tags,
        last_message,
        tree,
    })
}

pub async fn history(dir: &Path) -> Result<Vec<Commit>> {
    ensure_initialized(dir)?;
    if run_git(dir, &["rev-parse", "--verify", "HEAD"], None, None)
        .await
        .is_err()
    {
        return Ok(Vec::new());
    }
    commits(dir, &["-100"]).await
}

async fn commits(dir: &Path, revisions: &[&str]) -> Result<Vec<Commit>> {
    let mut args = vec![
        "log",
        "--date=short",
        "--format=%H%x00%an%x00%ad%x00%s%x00%D",
    ];
    args.extend_from_slice(revisions);
    args.push("--");
    let output = run_git(dir, &args, None, None).await?;
    Ok(output
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(5, '\0');
            Some(Commit {
                hash: parts.next()?.into(),
                author: parts.next()?.into(),
                date: parts.next()?.into(),
                subject: parts.next()?.into(),
                refs: parts.next()?.into(),
            })
        })
        .collect())
}

#[derive(Deserialize)]
pub struct GitRange {
    pub head: String,
    pub base: Option<String>,
}

fn validate_hash(hash: &str) -> Result<()> {
    if !matches!(hash.len(), 40 | 64) || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(DockForgeError::InvalidInput("提交编号无效".into()));
    }
    Ok(())
}

impl GitRange {
    fn compare_args<'a>(&'a self, dir: &Path, path: Option<&'a str>) -> Result<Vec<&'a str>> {
        ensure_initialized(dir)?;
        for hash in std::iter::once(&self.head).chain(self.base.as_ref()) {
            validate_hash(hash)?;
        }
        let mut args = vec!["--literal-pathspecs"];
        if self.base.is_some() {
            args.push("diff");
        } else {
            args.extend(["show", "--format=", "--root", "--diff-merges=first-parent"]);
        }
        args.extend([
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "--no-renames",
        ]);
        if path.is_none() {
            args.extend(["--name-status", "-z"]);
        }
        if let Some(base) = &self.base {
            args.push(base);
        }
        args.extend([&self.head, "--"]);
        if let Some(file) = path {
            if file.is_empty()
                || file.ends_with('/')
                || is_sensitive_filename(file.rsplit('/').next().unwrap_or_default())
            {
                return Err(DockForgeError::SecurityViolation("不可预览此文件".into()));
            }
            args.push(file);
        }
        Ok(args)
    }

    pub async fn changes(&self, dir: &Path) -> Result<Vec<Change>> {
        let output = run_git(dir, &self.compare_args(dir, None)?, None, None).await?;
        let mut entries = output.split_terminator('\0');
        let mut files = Vec::new();
        while let (Some(status), Some(path)) = (entries.next(), entries.next()) {
            files.push(Change::new(path, status));
        }
        Ok(files)
    }

    pub async fn patch(&self, dir: &Path, path: &str) -> Result<String> {
        run_git(dir, &self.compare_args(dir, Some(path))?, None, None).await
    }
}

fn checked_change(change: Option<&Change>, allow_sensitive: bool) -> Result<&Change> {
    let change =
        change.ok_or_else(|| DockForgeError::InvalidInput("文件已变化，请刷新更改列表".into()))?;
    if (change.sensitive && !allow_sensitive) || change.path.ends_with('/') {
        return Err(DockForgeError::SecurityViolation(
            "敏感文件需要单独确认，嵌套仓库请单独管理".into(),
        ));
    }
    Ok(change)
}

pub async fn diff(dir: &Path, path: &str) -> Result<String> {
    let mut text = String::new();
    stream_diff(dir, path, None, |part| {
        text.push_str(&part);
        Ok(())
    })
    .await?;
    Ok(text)
}

pub async fn stream_diff(
    dir: &Path,
    path: &str,
    range: Option<&GitRange>,
    mut send: impl FnMut(String) -> Result<()>,
) -> Result<()> {
    let args = if let Some(range) = range {
        range.compare_args(dir, Some(path))?
    } else {
        ensure_initialized(dir)?;
        let tree = read_tree(dir, false, Some(path)).await?;
        let file = checked_change(tree.changes.iter().find(|file| file.path == path), false)?;
        if file.status == "?" || file.status.starts_with('A') {
            return send(new_file_preview(dir, path).await?);
        }
        let mut args = vec![
            "--literal-pathspecs",
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
        ];
        if file.untracking {
            args.push("--cached");
        }
        args.extend(["HEAD", "--", path]);
        args
    };
    let mut chunk = String::new();
    crate::git_sync::stream_git(dir, &args, b'\n', |line| {
        chunk.push_str(&String::from_utf8_lossy(line));
        if chunk.len() >= 65536 {
            send(std::mem::take(&mut chunk))?;
        }
        Ok(true)
    })
    .await?;
    if !chunk.is_empty() {
        send(chunk)?;
    }
    Ok(())
}

async fn new_file_preview(dir: &Path, path: &str) -> Result<String> {
    let full = dir.join(path);
    let meta = tokio::fs::symlink_metadata(&full).await?;
    if !meta.is_file()
        || meta.len() > 512 * 1024
        || !tokio::fs::canonicalize(&full)
            .await?
            .starts_with(tokio::fs::canonicalize(dir).await?)
    {
        return Ok("不预览链接或超过 512 KiB 的新文件".into());
    }
    let data = tokio::fs::read(full).await?;
    if data.is_empty() {
        return Ok("新增空文件".into());
    }
    if data.contains(&0) {
        return Ok("二进制文件".into());
    }
    Ok(String::from_utf8_lossy(&data)
        .lines()
        .map(|line| format!("+{line}\n"))
        .collect())
}

async fn validate_branch(dir: &Path, branch: &str) -> Result<()> {
    if branch.starts_with('-') || branch.contains("@{") || branch == "HEAD" {
        return Err(DockForgeError::InvalidInput("分支名无效".into()));
    }
    run_git(dir, &["check-ref-format", "--branch", branch], None, None).await?;
    Ok(())
}

async fn checkout_revision(dir: &Path, revision: &str) -> Result<()> {
    // Resolve a known tag or a hexadecimal object ID before passing it to switch.
    let reference = if overview(dir).await?.tags.iter().any(|tag| tag == revision) {
        format!("refs/tags/{revision}")
    } else if (7..=64).contains(&revision.len()) && revision.bytes().all(|b| b.is_ascii_hexdigit())
    {
        revision.to_owned()
    } else {
        return Err(DockForgeError::InvalidInput(
            "请选择标签或输入至少 7 位提交哈希".into(),
        ));
    };
    let id = run_git(
        dir,
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{reference}^{{commit}}"),
        ],
        None,
        None,
    )
    .await?;
    let id = id.trim();
    validate_hash(id)?;
    run_git(
        dir,
        &["switch", "--no-overwrite-ignore", "--detach", id],
        None,
        None,
    )
    .await?;
    Ok(())
}

async fn switch_branch(
    dir: &Path,
    branch: &str,
    create: bool,
    tracking: Option<String>,
    start: Option<String>,
) -> Result<()> {
    validate_branch(dir, branch).await?;
    let mut args = vec!["switch", "--no-overwrite-ignore"];
    let upstream;
    match (create, tracking, start.as_deref()) {
        (false, None, None) => args.extend(["--no-guess", branch]),
        (true, None, None) => args.extend(["-c", branch]),
        (true, Some(name), None) => {
            if !overview(dir).await?.remote_branches.contains(&name) {
                return Err(DockForgeError::InvalidInput(
                    "请选择已提取的远程分支".into(),
                ));
            }
            upstream = format!("refs/remotes/{name}");
            args.extend(["--track", "-c", branch, &upstream]);
        }
        (true, None, Some(reference)) => {
            let repo = overview(dir).await?;
            let exists = reference
                .strip_prefix("refs/heads/")
                .is_some_and(|name| repo.branches.iter().any(|b| b == name))
                || reference
                    .strip_prefix("refs/remotes/")
                    .is_some_and(|name| repo.remote_branches.iter().any(|b| b == name));
            if !exists {
                return Err(DockForgeError::InvalidInput(
                    "源分支不存在，请刷新分支列表".into(),
                ));
            }
            // 从远程分支派生新分支时，不将原远程分支设为推送目标。
            args.extend(["--no-track", "-c", branch, reference]);
        }
        _ => {
            return Err(DockForgeError::InvalidInput(
                "创建起点与跟踪目标不能同时指定，且仅限新建分支".into(),
            ))
        }
    }
    run_git(dir, &args, None, None).await?;
    Ok(())
}

async fn add_worktree(dir: &Path, branch: &str, head: &str, directory: &str) -> Result<()> {
    validate_branch(dir, branch).await?;
    validate_hash(head)?;
    let dest = Path::new(directory);
    if !dest.is_absolute()
        || !dest.is_dir()
        || dest.canonicalize()?.starts_with(dir.canonicalize()?)
        || fs::read_dir(dest)?.next().is_some()
    {
        return Err(DockForgeError::InvalidInput(
            "请选择项目库之外的空目录".into(),
        ));
    }
    if working_tree(dir).await?.head.as_deref() != Some(head) {
        return Err(DockForgeError::InvalidInput(
            "当前提交已变化，请重新创建工作树".into(),
        ));
    }
    run_git(
        dir,
        &["worktree", "add", "-b", branch, "--", directory, head],
        None,
        None,
    )
    .await?;
    Ok(())
}

impl GitSyncEngine {
    pub async fn git_action(
        &self,
        dir: &Path,
        config: &SyncConfig,
        action: GitAction,
    ) -> Result<()> {
        if !matches!(action, GitAction::Init | GitAction::Remote { .. }) {
            ensure_initialized(dir)?;
        }
        if !matches!(
            action,
            GitAction::Resolve(_) | GitAction::Sequence { .. } | GitAction::Fetch { .. }
        ) && dir.join(".git").exists()
            && integration::in_progress(dir).await?
        {
            return Err(DockForgeError::InvalidInput(
                "请先完成或中止正在进行的 Git 操作".into(),
            ));
        }
        match action {
            GitAction::Init => self.init_workspace(dir, config).await?,
            GitAction::Integrate(request) => request.start(self, dir, config).await?,
            GitAction::Resolve(request) => request.apply(dir).await?,
            GitAction::Sequence { token, step } => integration::advance(dir, &token, step).await?,
            GitAction::Track { paths } => index::track(dir, &paths).await?,
            GitAction::Ignore { plan } => ignore::apply(dir, plan).await?,
            GitAction::ForceAdd {
                path,
                ignored,
                confirmed,
            } => {
                if !confirmed {
                    return Err(DockForgeError::InvalidInput("请先确认要添加的文件".into()));
                }
                ignore::force_add(dir, &path, ignored).await?
            }
            GitAction::Untrack { path } => index::untrack(dir, &path).await?,
            GitAction::Rollback { head, files } => {
                index::rollback(dir, head.as_deref(), &files).await?
            }
            GitAction::Reset {
                branch,
                head,
                commit,
                mode,
            } => {
                index::reset(dir, &branch, &head, &commit, mode).await?;
            }
            GitAction::Squash {
                branch,
                head,
                commits,
                message,
            } => {
                squash::apply(dir, &branch, &head, &commits, message.trim()).await?;
            }
            GitAction::Commit {
                message,
                files,
                amend,
            } => {
                index::commit(dir, &files, message.trim(), amend.as_deref()).await?;
            }
            GitAction::Checkout { revision } => checkout_revision(dir, &revision).await?,
            GitAction::Worktree {
                branch,
                head,
                directory,
            } => add_worktree(dir, &branch, &head, &directory).await?,
            GitAction::Switch {
                branch,
                create,
                tracking,
                start,
            } => switch_branch(dir, &branch, create, tracking, start).await?,
            GitAction::Remote {
                name,
                url,
                previous,
            } => {
                remote::validate(&name, &url)?;
                if !dir.join(".git").exists() {
                    self.init_workspace(dir, config).await?;
                }
                remote::save(dir, previous.as_deref(), &name, &url).await?;
            }
            GitAction::RemoveRemote { name } => {
                remote::remove(dir, &name).await?;
            }
            GitAction::Fetch { remote, background } => {
                self.fetch_remote(dir, config, &remote, background).await?
            }
            GitAction::Pull { remote } => {
                Integration::pull(dir, remote)
                    .await?
                    .start(self, dir, config)
                    .await?
            }
            GitAction::Push {
                target,
                tags,
                confirmed,
            } => self.push(dir, config, target, tags, confirmed).await?,
        }
        Ok(())
    }

    async fn init_workspace(&self, dir: &Path, config: &SyncConfig) -> Result<()> {
        if dir.join(".git").exists() {
            return Err(DockForgeError::AlreadyExists("Git 仓库已存在".into()));
        }
        run_git(dir, &["init", "-b", "main"], None, None).await?;
        let ignore = dir.join(".gitignore");
        if !ignore.is_symlink() && !ignore.try_exists()? {
            ensure_library_gitignore(dir, &config.include_env_stacks)?;
        }
        self.apply_local_author(dir, config).await;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::InMemorySecretStore;
    use std::sync::Arc;

    #[tokio::test]
    async fn ignored_paths_are_separate_from_changes() {
        let local = tempfile::tempdir().unwrap();
        let dir = local.path();
        run_git(dir, &["init"], None, None).await.unwrap();
        fs::create_dir_all(dir.join("项目/cache")).unwrap();
        fs::write(dir.join(".gitignore"), "*.local\ncache/\n").unwrap();
        fs::write(dir.join("项目/开发 环境.local"), "").unwrap();
        fs::write(dir.join("项目/cache/test.txt"), "").unwrap();
        fs::write(dir.join("项目/服务.yaml"), "").unwrap();
        let tree = working_tree(dir).await.unwrap();
        assert!(tree.ignored.contains(&"项目/开发 环境.local".into()));
        assert!(tree.ignored.contains(&"项目/cache/".into()));
        assert_eq!(tree.changes.len(), 2);
        assert!(tree
            .changes
            .iter()
            .any(|c| c.path == "项目/服务.yaml" && c.status == "?"));
    }

    #[tokio::test]
    async fn selected_commits_keep_other_staged_files_and_existing_history() {
        let local = tempfile::tempdir().unwrap();
        let dir = local.path();
        let engine = GitSyncEngine::new(Arc::new(InMemorySecretStore::default()));
        let cfg = SyncConfig {
            commit_author_name: Some("Test".into()),
            commit_author_email: Some("test@example.com".into()),
            ..Default::default()
        };
        fs::write(dir.join(".gitignore"), "custom\n").unwrap();
        engine.git_action(dir, &cfg, GitAction::Init).await.unwrap();
        assert_eq!(
            fs::read_to_string(dir.join(".gitignore")).unwrap(),
            "custom\n"
        );
        let path = "示例 [1].yml";
        fs::write(dir.join(path), "first\n").unwrap();
        fs::write(dir.join(".env"), "PRIVATE=1\n").unwrap();
        run_git(dir, &["add", ".gitignore"], None, None)
            .await
            .unwrap();
        let commit = |name: &str, status: &str| GitAction::Commit {
            files: vec![SelectedFile {
                path: name.into(),
                status: status.into(),
                untracking: false,
                confirmed: false,
            }],
            amend: None,
            message: "选择文件".into(),
        };
        assert!(engine
            .git_action(dir, &cfg, commit(".env", "?"))
            .await
            .is_err());
        assert!(diff(dir, ".env").await.is_err());
        assert!(diff(dir, "../.git/config").await.is_err());
        assert_eq!(diff(dir, path).await.unwrap(), "+first\n");
        assert!(engine
            .git_action(dir, &cfg, commit(path, "A"))
            .await
            .is_err());
        assert!(history(dir).await.unwrap().is_empty());
        run_git(dir, &["--literal-pathspecs", "add", "--", path], None, None)
            .await
            .unwrap();
        engine
            .git_action(dir, &cfg, commit(path, "A"))
            .await
            .unwrap();
        let staged = run_git(dir, &["diff", "--cached", "--name-only"], None, None)
            .await
            .unwrap();
        assert_eq!(staged.trim(), ".gitignore");
        fs::write(dir.join(path), "second\n").unwrap();
        let patch = diff(dir, path).await.unwrap();
        assert!(patch.contains("-first") && patch.contains("+second"));
        engine
            .git_action(dir, &cfg, commit(path, "M"))
            .await
            .unwrap();
        assert_eq!(history(dir).await.unwrap().len(), 2);
        assert!(engine.git_action(dir, &cfg, GitAction::Init).await.is_err());
        engine
            .git_action(
                dir,
                &cfg,
                GitAction::Switch {
                    branch: "test".into(),
                    create: true,
                    tracking: None,
                    start: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(
            overview(dir).await.unwrap().tree.branch.as_deref(),
            Some("test")
        );
        engine
            .git_action(
                dir,
                &cfg,
                GitAction::Switch {
                    branch: "main".into(),
                    create: false,
                    tracking: None,
                    start: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(history(dir).await.unwrap().len(), 2);

        let remote = tempfile::tempdir().unwrap();
        run_git(remote.path(), &["init", "--bare", "-b", "main"], None, None)
            .await
            .unwrap();
        let url = remote.path().to_string_lossy().to_string();
        let set_remote = |name: &str, previous: Option<&str>| GitAction::Remote {
            name: name.into(),
            previous: previous.map(str::to_owned),
            url: url.clone(),
        };
        engine
            .git_action(dir, &cfg, set_remote("origin", None))
            .await
            .unwrap();
        engine
            .git_action(dir, &cfg, set_remote("backup", None))
            .await
            .unwrap();
        let state = overview(dir).await.unwrap();
        assert_eq!(state.remotes.len(), 2);
        assert_eq!(state.default_remote.as_deref(), Some("origin"));
        assert!(state.tree.ahead > 0);
        engine
            .git_action(dir, &cfg, set_remote("mirror", Some("backup")))
            .await
            .unwrap();
        engine
            .git_action(
                dir,
                &cfg,
                GitAction::RemoveRemote {
                    name: "mirror".into(),
                },
            )
            .await
            .unwrap();
        assert_eq!(overview(dir).await.unwrap().remotes.len(), 1);
        let preview = engine.push_preview(dir, &cfg, "origin").await.unwrap();
        assert_eq!(preview.commits.len(), 2);
        let mut range = GitRange {
            head: preview.commits[0].hash.clone(),
            base: Some(preview.base),
        };
        let changes = range.changes(dir).await.unwrap();
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].path, path);
        assert_eq!(changes[0].status, "A");
        range.base = None;
        assert_eq!(range.changes(dir).await.unwrap()[0].status, "M");
        assert!(range.patch(dir, path).await.unwrap().contains("-first"));
        assert!(range.patch(dir, ".env").await.is_err());
        range.head = "--all".into();
        assert!(range.changes(dir).await.is_err());
        let mut stale = engine
            .push_preview(dir, &cfg, "origin")
            .await
            .unwrap()
            .target;
        stale.head = preview.commits[1].hash.clone();
        assert!(engine
            .git_action(
                dir,
                &cfg,
                GitAction::Push {
                    target: stale,
                    confirmed: false,
                    tags: TagMode::None
                }
            )
            .await
            .is_err());
        engine
            .git_action(
                dir,
                &cfg,
                GitAction::Push {
                    target: preview.target,
                    confirmed: false,
                    tags: TagMode::None,
                },
            )
            .await
            .unwrap();
        assert!(engine
            .push_preview(dir, &cfg, "origin")
            .await
            .unwrap()
            .commits
            .is_empty());
        let count = run_git(remote.path(), &["rev-list", "--count", "HEAD"], None, None)
            .await
            .unwrap();
        assert_eq!(count.trim(), "2");
        assert_eq!(overview(dir).await.unwrap().tree.ahead, 0);
        engine
            .git_action(
                dir,
                &cfg,
                GitAction::Fetch {
                    remote: "origin".into(),
                    background: false,
                },
            )
            .await
            .unwrap();
        engine
            .git_action(
                dir,
                &cfg,
                GitAction::Pull {
                    remote: "origin".into(),
                },
            )
            .await
            .unwrap();
        assert_eq!(history(dir).await.unwrap().len(), 2);
    }

    #[test]
    fn validates_remote_input() {
        for invalid in ["-v", "https://token@example.com/test", "ext::cmd", ""] {
            assert!(remote::validate("origin", invalid).is_err());
        }
        for valid in [
            "https://example.com/test.git",
            "git@example.com:user/test.git",
        ] {
            assert!(remote::validate("origin", valid).is_ok());
            assert!(remote::validate("--mirror", valid).is_err());
        }
    }
}
