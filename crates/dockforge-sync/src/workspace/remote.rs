use std::path::Path;

use dockforge_core::{DockForgeError, GitProvider, Result, SyncConfig};
use serde::{Deserialize, Serialize};

use super::{commits, ensure_initialized, run_git, Commit, GitSyncEngine};
use crate::git_sync::contains_embedded_credentials;

#[derive(Serialize, Deserialize, PartialEq, Eq)]
pub struct Remote {
    name: String,
    url: String,
}

pub(super) fn default_for(remotes: &[Remote], tree: &super::WorkingTree) -> Option<String> {
    remotes
        .iter()
        .filter(|r| tracked_branch(&r.name, tree).is_some())
        .max_by_key(|r| r.name.len())
        .or_else(|| remotes.iter().find(|r| r.name == "origin"))
        .or_else(|| remotes.first())
        .map(|r| r.name.clone())
}

pub(super) fn tracked_branch<'a>(name: &str, tree: &'a super::WorkingTree) -> Option<&'a str> {
    tree.upstream
        .as_deref()?
        .strip_prefix(name)?
        .strip_prefix('/')
}

fn destination(name: &str, tree: &super::WorkingTree) -> Result<String> {
    let local = tree
        .branch
        .as_deref()
        .ok_or_else(|| DockForgeError::InvalidInput("请先切换到本地分支".into()))?;
    Ok(tracked_branch(name, tree).unwrap_or(local).to_owned())
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PushTarget {
    remote: Remote,
    branch: String,
    remote_branch: String,
    remote_head: Option<String>,
    upstream: Option<String>,
    pub(super) head: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PushPreview {
    pub target: PushTarget,
    pub base: String,
    pub commits: Vec<Commit>,
    pub sensitive_paths: Vec<String>,
}

// 逐个提交检查文件名，避免中途添加又删除的私密文件从最终 diff 中消失。
async fn sensitive_paths(dir: &Path, range: &str) -> Result<Vec<String>> {
    let paths = run_git(
        dir,
        &[
            "log",
            "--format=",
            "--name-only",
            "--no-renames",
            "--diff-merges=first-parent",
            "--diff-filter=AMT",
            "-z",
            range,
            "--",
        ],
        None,
        None,
    )
    .await?;
    let mut result: Vec<_> = paths
        .split_terminator('\0')
        .filter(|path| super::is_sensitive_filename(path.rsplit('/').next().unwrap_or_default()))
        .map(str::to_owned)
        .collect();
    result.sort();
    result.dedup();
    Ok(result)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TagMode {
    None,
    All,
    Follow,
}

fn check_name(name: &str) -> Result<()> {
    if name.is_empty() || name.starts_with('-') || name.contains(['\n', '\r', '\t', ' ']) {
        return Err(DockForgeError::InvalidInput("远程名称无效".into()));
    }
    Ok(())
}

pub(super) fn validate(name: &str, url: &str) -> Result<()> {
    check_name(name)?;
    let network = if url.starts_with("git@") {
        url.split_once(':')
            .is_some_and(|(host, path)| host.len() > 4 && !path.is_empty())
    } else {
        url::Url::parse(url).is_ok_and(|parsed| {
            matches!(parsed.scheme(), "https" | "http" | "ssh")
                && parsed.host().is_some()
                && parsed.password().is_none()
                && parsed.query().is_none()
                && parsed.fragment().is_none()
        })
    };
    if url.contains(['\n', '\r'])
        || contains_embedded_credentials(url)
        || (!network && !Path::new(url).is_absolute())
    {
        return Err(DockForgeError::InvalidInput(
            "请输入 HTTPS、SSH 地址或本地绝对路径，请勿在地址内填写令牌".into(),
        ));
    }
    Ok(())
}

pub(super) async fn list(dir: &Path) -> Result<Vec<Remote>> {
    let output = run_git(dir, &["remote", "-v"], None, None).await?;
    Ok(output
        .lines()
        .filter_map(|line| {
            let (name, url) = line.strip_suffix(" (fetch)")?.split_once('\t')?;
            Some(Remote {
                name: name.to_owned(),
                url: if validate(name, url).is_ok() {
                    url.to_owned()
                } else {
                    String::new()
                },
            })
        })
        .collect())
}

pub(super) async fn save(dir: &Path, previous: Option<&str>, name: &str, url: &str) -> Result<()> {
    let Some(old) = previous else {
        run_git(dir, &["remote", "add", name, url], None, None).await?;
        return Ok(());
    };
    check_name(old)?;
    if old != name {
        run_git(dir, &["remote", "rename", old, name], None, None).await?;
    }
    if let Err(e) = run_git(dir, &["remote", "set-url", name, url], None, None).await {
        if old != name {
            let _ = run_git(dir, &["remote", "rename", name, old], None, None).await;
        }
        return Err(e);
    }
    Ok(())
}

pub(super) async fn remove(dir: &Path, name: &str) -> Result<()> {
    check_name(name)?;
    run_git(dir, &["remote", "remove", name], None, None).await?;
    Ok(())
}

async fn resolve(dir: &Path, name: &str) -> Result<Remote> {
    check_name(name)?;
    let url = run_git(dir, &["remote", "get-url", name], None, None).await?;
    let url = url.trim().to_owned();
    validate(name, &url)?;
    Ok(Remote {
        name: name.into(),
        url,
    })
}

async fn current_target(dir: &Path, name: &str) -> Result<PushTarget> {
    ensure_initialized(dir)?;
    let remote = resolve(dir, name).await?;
    let push_url = run_git(
        dir,
        &["remote", "get-url", "--push", "--all", name],
        None,
        None,
    )
    .await?;
    if push_url.trim() != remote.url {
        return Err(DockForgeError::InvalidInput(
            "推送地址与显示的地址不一致，请先检查 Git 远程配置".into(),
        ));
    }
    let tree = super::working_tree(dir).await?;
    let remote_branch = destination(name, &tree)?;
    Ok(PushTarget {
        remote,
        branch: tree.branch.unwrap_or_default(),
        remote_branch,
        remote_head: None,
        upstream: tree.upstream,
        head: tree
            .head
            .ok_or_else(|| DockForgeError::InvalidInput("当前分支尚无提交".into()))?,
    })
}

impl GitSyncEngine {
    fn remote_auth(&self, config: &SyncConfig, remote: &Remote) -> Option<String> {
        if config.provider != GitProvider::S3 && config.remote_url.trim() == remote.url {
            self.resolve_auth_header(config)
        } else {
            None
        }
    }

    pub(super) async fn fetch_remote(
        &self,
        dir: &Path,
        config: &SyncConfig,
        name: &str,
        background: bool,
    ) -> Result<()> {
        let remote = resolve(dir, name).await?;
        let auth = self.remote_auth(config, &remote);
        if !background {
            run_git(dir, &["fetch", name], auth.as_deref(), None).await?;
            return Ok(());
        }
        // 菜单只刷新远程跟踪引用，不受单分支克隆限制，也不覆盖拉取正在使用的 FETCH_HEAD。
        let heads = format!("+refs/heads/*:refs/remotes/{name}/*");
        let args = [
            "-c",
            "credential.interactive=false",
            "fetch",
            "--no-tags",
            "--no-recurse-submodules",
            "--no-write-fetch-head",
            "--no-prune",
            "--refmap=",
            name,
            &heads,
        ];
        let env = [
            ("GCM_INTERACTIVE", "Never"),
            ("SSH_ASKPASS_REQUIRE", "never"),
        ];
        tokio::time::timeout(
            std::time::Duration::from_secs(20),
            run_git(dir, &args, auth.as_deref(), Some(&env)),
        )
        .await
        .map_err(|_| DockForgeError::Sync("刷新远程分支超时".into()))??;
        Ok(())
    }

    pub(super) async fn fetch_branch(
        &self,
        dir: &Path,
        config: &SyncConfig,
        name: &str,
        tree: &super::WorkingTree,
    ) -> Result<(String, String)> {
        let remote = resolve(dir, name).await?;
        let auth = self.remote_auth(config, &remote);
        let source = destination(name, tree)?;
        let branch = format!("refs/heads/{source}");
        run_git(dir, &["fetch", name, &branch], auth.as_deref(), None).await?;
        let hash = run_git(
            dir,
            &["rev-parse", "--verify", "FETCH_HEAD^{commit}"],
            None,
            None,
        )
        .await?;
        Ok((hash.trim().to_owned(), format!("{name}/{source}")))
    }

    pub async fn push_preview(
        &self,
        dir: &Path,
        config: &SyncConfig,
        name: &str,
    ) -> Result<PushPreview> {
        let mut target = current_target(dir, name).await?;
        let auth = self.remote_auth(config, &target.remote);
        let branch = format!("refs/heads/{}", target.remote_branch);
        let refs = run_git(
            dir,
            &["ls-remote", "--heads", name, &branch],
            auth.as_deref(),
            None,
        )
        .await?;
        target.remote_head = refs
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .find(|(_, reference)| *reference == branch)
            .map(|(hash, _)| hash.to_owned());
        let base;
        let range;
        if let Some(hash) = &target.remote_head {
            run_git(
                dir,
                &["merge-base", "--is-ancestor", hash, &target.head],
                None,
                None,
            )
            .await
            .map_err(|_| DockForgeError::Sync("远程有尚未合入的提交，请先拉取并检查分支".into()))?;
            base = hash.to_owned();
            range = format!("{base}..{}", target.head);
        } else {
            // 首次发布没有远程基线，通过 Git 获取当前对象格式的空树。
            base = run_git(dir, &["hash-object", "-t", "tree", "--stdin"], None, None)
                .await?
                .trim()
                .into();
            range = target.head.clone();
        }
        let revisions = [&*range];
        let (commits, sensitive_paths) =
            tokio::try_join!(commits(dir, &revisions), sensitive_paths(dir, &range))?;
        Ok(PushPreview {
            target,
            base,
            commits,
            sensitive_paths,
        })
    }

    pub(super) async fn push(
        &self,
        dir: &Path,
        config: &SyncConfig,
        target: PushTarget,
        tags: TagMode,
        confirmed: bool,
    ) -> Result<()> {
        let name = &target.remote.name;
        let preview = self.push_preview(dir, config, name).await?;
        if preview.target != target {
            return Err(DockForgeError::InvalidInput(
                "分支、提交或远程状态已变化，请重新预览".into(),
            ));
        }
        if !confirmed && !preview.sensitive_paths.is_empty() {
            return Err(DockForgeError::SecurityViolation(
                "待推送的提交历史中包含敏感文件，请在推送窗口检查并确认".into(),
            ));
        }
        let auth = self.remote_auth(config, &target.remote);
        let tag_flag = match tags {
            TagMode::None => "--no-follow-tags",
            TagMode::All => "--tags",
            TagMode::Follow => "--follow-tags",
        };
        let refspec = format!(
            "refs/heads/{}:refs/heads/{}",
            target.branch, target.remote_branch
        );
        let mut args = vec!["push", tag_flag];
        // 只有首次发布才设置上游。向其他远程推送不改变后续拉取的来源。
        if target.upstream.is_none() {
            args.push("--set-upstream");
        }
        args.extend([name.as_str(), refspec.as_str()]);
        run_git(dir, &args, auth.as_deref(), None).await?;
        Ok(())
    }
}
