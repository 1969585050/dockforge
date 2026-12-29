use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;

use dockforge_core::{
    ensure_library_gitignore, AuthMode, DockForgeError, GitProvider, Result, SecretStore,
    SyncConfig, SyncStatus,
};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::Command;

use crate::provider::{build_basic_auth_header, default_username_for_provider};
use crate::s3_sync::{s3_secret_account_key, S3SyncEngine};
use crate::secrets::SECRET_SERVICE_NAME;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn secret_account_key(remote_url: &str) -> String {
    let trimmed = remote_url.trim();
    if trimmed.is_empty() {
        "default".to_string()
    } else {
        trimmed.to_string()
    }
}

fn config_account(config: &SyncConfig) -> String {
    if config.provider == GitProvider::S3 {
        s3_secret_account_key(&config.s3_endpoint, &config.s3_bucket)
    } else {
        secret_account_key(&config.remote_url)
    }
}

#[derive(Clone)]
pub struct GitSyncEngine {
    secrets: Arc<dyn SecretStore>,
}

impl GitSyncEngine {
    pub fn new(secrets: Arc<dyn SecretStore>) -> Self {
        Self { secrets }
    }

    fn store_token(&self, account: &str, token: &str) -> Result<()> {
        let token = token.trim();
        if token.is_empty() {
            self.secrets.delete_secret(SECRET_SERVICE_NAME, account)
        } else {
            self.secrets.set_secret(SECRET_SERVICE_NAME, account, token)
        }
    }

    fn token(&self, account: &str) -> Option<String> {
        self.secrets
            .get_secret(SECRET_SERVICE_NAME, account)
            .ok()
            .flatten()
    }

    pub fn save_token(&self, remote_url: &str, token: &str) -> Result<()> {
        self.store_token(&secret_account_key(remote_url), token)
    }

    pub fn has_token(&self, remote_url: &str) -> bool {
        self.token(&secret_account_key(remote_url)).is_some()
    }

    pub fn save_token_for_config(&self, config: &SyncConfig, token: &str) -> Result<()> {
        self.store_token(&config_account(config), token)
    }

    pub fn has_token_for_config(&self, config: &SyncConfig) -> bool {
        self.token(&config_account(config)).is_some()
    }

    pub async fn status(&self, library_dir: &Path, config: &SyncConfig) -> SyncStatus {
        if config.provider == GitProvider::S3 {
            return S3SyncEngine::new(self.secrets.clone())
                .status(library_dir, config)
                .await;
        }
        let git_available = run_git(library_dir, &["--version"], None, None)
            .await
            .is_ok();
        let has_token = self.has_token(&config.remote_url);

        if !git_available {
            return SyncStatus {
                has_token,
                message: Some("未检测到 Git CLI，请先安装 Git".to_string()),
                ..Default::default()
            };
        }

        if !library_dir.join(".git").exists() {
            return SyncStatus {
                git_available,
                branch: Some(config.branch.clone()),
                has_token,
                message: Some("项目目录尚未初始化 Git 同步仓库".to_string()),
                ..Default::default()
            };
        }

        let remote_url = run_git(library_dir, &["remote", "get-url", "origin"], None, None)
            .await
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let status = crate::workspace::working_tree(library_dir)
            .await
            .unwrap_or_default();

        SyncStatus {
            git_available: true,
            initialized: true,
            remote_url,
            branch: status.branch.or_else(|| Some(config.branch.clone())),
            ahead: status.ahead,
            behind: status.behind,
            changed_files: status.changes.into_iter().map(|file| file.path).collect(),
            has_conflicts: status.has_conflicts,
            has_token,
            message: None,
        }
    }

    pub async fn init_or_connect(
        &self,
        library_dir: &Path,
        config: &SyncConfig,
    ) -> Result<SyncStatus> {
        if config.provider == GitProvider::S3 {
            return S3SyncEngine::new(self.secrets.clone())
                .init_or_connect(library_dir, config)
                .await;
        }
        let remote = config.remote_url.trim();
        if remote.is_empty() {
            return Err(DockForgeError::InvalidInput(
                "请先填写远端 Git 仓库地址".to_string(),
            ));
        }
        if contains_embedded_credentials(remote) {
            return Err(DockForgeError::SecurityViolation(
                "出于安全考虑，请勿在仓库 URL 中嵌入用户名或 Token，请使用 Token 输入框"
                    .to_string(),
            ));
        }

        let branch = if config.branch.trim().is_empty() {
            "main"
        } else {
            config.branch.trim()
        };

        fs::create_dir_all(library_dir)?;
        ensure_library_gitignore(library_dir, &config.include_env_stacks)?;

        let has_git = library_dir.join(".git").exists();
        if !has_git {
            if is_dir_empty_except_gitignore(library_dir)? {
                // 空项目目录直接尝试 clone 远端内容
                let parent = library_dir.parent().unwrap_or_else(|| Path::new("."));
                let tmp_name = format!(
                    ".dockforge-clone-{}",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis())
                        .unwrap_or(0)
                );
                let tmp_dir = parent.join(tmp_name);
                let auth = self.resolve_auth_header(config);
                let clone_res = run_git(
                    parent,
                    &["clone", remote, &tmp_dir.to_string_lossy()],
                    auth.as_deref(),
                    None,
                )
                .await;

                if clone_res.is_ok() && tmp_dir.join(".git").exists() {
                    move_dir_contents(&tmp_dir, library_dir)?;
                    let _ = fs::remove_dir_all(&tmp_dir);
                    ensure_library_gitignore(library_dir, &config.include_env_stacks)?;
                    let has_commit =
                        run_git(library_dir, &["rev-parse", "--verify", "HEAD"], None, None)
                            .await
                            .is_ok();
                    if !has_commit {
                        let head_ref = format!("refs/heads/{branch}");
                        let _ = run_git(
                            library_dir,
                            &["symbolic-ref", "HEAD", &head_ref],
                            None,
                            None,
                        )
                        .await;
                    }
                    self.apply_local_author(library_dir, config).await;
                    return Ok(self.status(library_dir, config).await);
                }
                let _ = fs::remove_dir_all(&tmp_dir);
            }

            run_git(library_dir, &["init", "-b", branch], None, None).await?;
        }

        let existing_remote = run_git(library_dir, &["remote", "get-url", "origin"], None, None)
            .await
            .ok();
        if existing_remote.is_some() {
            run_git(
                library_dir,
                &["remote", "set-url", "origin", remote],
                None,
                None,
            )
            .await?;
        } else {
            run_git(
                library_dir,
                &["remote", "add", "origin", remote],
                None,
                None,
            )
            .await?;
        }

        self.apply_local_author(library_dir, config).await;
        Ok(self.status(library_dir, config).await)
    }

    pub async fn pull(&self, library_dir: &Path, config: &SyncConfig) -> Result<String> {
        if config.provider == GitProvider::S3 {
            return S3SyncEngine::new(self.secrets.clone())
                .pull(library_dir, config)
                .await;
        }
        ensure_initialized(library_dir)?;
        let branch = non_empty_branch(&config.branch);
        let auth = self.resolve_auth_header(config);

        let st = self.status(library_dir, config).await;
        if st.has_conflicts {
            return Err(DockForgeError::SyncConflict(
                "本地存在未解决的合并冲突，请先处理后再拉取".to_string(),
            ));
        }

        let output = run_git(
            library_dir,
            &["pull", "--no-rebase", "origin", branch],
            auth.as_deref(),
            None,
        )
        .await;

        match output {
            Ok(msg) => Ok(msg),
            Err(err) => {
                let text = err.to_string();
                if text.contains("CONFLICT") || text.to_lowercase().contains("conflict") {
                    Err(DockForgeError::SyncConflict(text))
                } else {
                    Err(err)
                }
            }
        }
    }

    pub async fn commit_and_push(
        &self,
        library_dir: &Path,
        config: &SyncConfig,
        commit_message: &str,
    ) -> Result<String> {
        if config.provider == GitProvider::S3 {
            return S3SyncEngine::new(self.secrets.clone())
                .commit_and_push(library_dir, config, commit_message)
                .await;
        }
        ensure_initialized(library_dir)?;
        ensure_library_gitignore(library_dir, &config.include_env_stacks)?;
        self.apply_local_author(library_dir, config).await;

        let branch = non_empty_branch(&config.branch);
        let auth = self.resolve_auth_header(config);

        run_git(library_dir, &["add", "-A"], None, None).await?;
        let staged = run_git(
            library_dir,
            &["diff", "--cached", "--name-only"],
            None,
            None,
        )
        .await?;

        let mut messages = Vec::new();
        if !staged.trim().is_empty() {
            let msg = if commit_message.trim().is_empty() {
                "chore: sync dockforge templates"
            } else {
                commit_message.trim()
            };
            let commit_out = run_git(library_dir, &["commit", "-m", msg], None, None).await?;
            messages.push(commit_out.trim().to_string());
        } else {
            messages.push("无新增本地变更需要提交".to_string());
        }

        let push_out = run_git(
            library_dir,
            &["push", "-u", "origin", branch],
            auth.as_deref(),
            None,
        )
        .await?;
        if !push_out.trim().is_empty() {
            messages.push(push_out.trim().to_string());
        } else {
            messages.push("已成功推送到远端仓库".to_string());
        }
        Ok(messages.join("\n"))
    }

    pub(crate) fn resolve_auth_header(&self, config: &SyncConfig) -> Option<String> {
        if config.auth_mode != AuthMode::HttpsToken {
            return None;
        }
        if !config.remote_url.trim().to_lowercase().starts_with("http") {
            return None;
        }
        let token = self.token(&secret_account_key(&config.remote_url))?;
        let username = default_username_for_provider(config.provider, &config.username);
        Some(build_basic_auth_header(&username, &token))
    }

    pub(crate) async fn apply_local_author(&self, library_dir: &Path, config: &SyncConfig) {
        if let Some(name) = &config.commit_author_name {
            if !name.trim().is_empty() {
                let _ = run_git(
                    library_dir,
                    &["config", "user.name", name.trim()],
                    None,
                    None,
                )
                .await;
            }
        }
        if let Some(email) = &config.commit_author_email {
            if !email.trim().is_empty() {
                let _ = run_git(
                    library_dir,
                    &["config", "user.email", email.trim()],
                    None,
                    None,
                )
                .await;
            }
        }
    }
}

pub(crate) fn ensure_initialized(library_dir: &Path) -> Result<()> {
    if !library_dir.join(".git").exists() {
        return Err(DockForgeError::Sync(
            "项目目录尚未初始化 Git 仓库".to_string(),
        ));
    }
    Ok(())
}

fn non_empty_branch(branch: &str) -> &str {
    let trimmed = branch.trim();
    if trimmed.is_empty() {
        "main"
    } else {
        trimmed
    }
}

pub(crate) fn contains_embedded_credentials(url: &str) -> bool {
    let lower = url.to_lowercase();
    if let Some(rest) = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
    {
        let host_part = rest.split('/').next().unwrap_or(rest);
        return host_part.contains('@');
    }
    false
}

fn is_dir_empty_except_gitignore(dir: &Path) -> Result<bool> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_name() != ".gitignore" {
            return Ok(false);
        }
    }
    Ok(true)
}

fn move_dir_contents(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let dst_path = PathBuf::from(dst).join(entry.file_name());
        if dst_path.exists() {
            if dst_path.is_dir() {
                fs::remove_dir_all(&dst_path)?;
            } else {
                fs::remove_file(&dst_path)?;
            }
        }
        fs::rename(entry.path(), dst_path)?;
    }
    Ok(())
}

pub(crate) async fn run_git(
    cwd: &Path,
    args: &[&str],
    auth_header: Option<&str>,
    extra_env: Option<&[(&str, &str)]>,
) -> Result<String> {
    let bytes = run_git_bytes(cwd, args, auth_header, extra_env).await?;
    Ok(String::from_utf8(bytes)
        .unwrap_or_else(|err| String::from_utf8_lossy(err.as_bytes()).into_owned()))
}

fn git_command(
    cwd: &Path,
    args: &[&str],
    auth_header: Option<&str>,
    extra_env: Option<&[(&str, &str)]>,
) -> Command {
    let mut cmd = Command::new("git");
    cmd.kill_on_drop(true).env("GIT_TERMINAL_PROMPT", "0");
    if let Some(envs) = extra_env {
        for (k, v) in envs {
            cmd.env(k, v);
        }
    }
    if let Some(header) = auth_header {
        cmd.arg("-c").arg(format!("http.extraheader={header}"));
    }
    cmd.args(args)
        .current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

// 按 NUL 字段或换行逐条消费，保留分隔符。分页满足后停止只读子进程。
// 同时排空 stderr，防止大量警告堵住 stdout。取消 future 时由 kill_on_drop 收尾。
pub(crate) async fn stream_git(
    cwd: &Path,
    args: &[&str],
    delimiter: u8,
    mut consume: impl FnMut(&[u8]) -> Result<bool>,
) -> Result<()> {
    let mut child = git_command(cwd, args, None, None)
        .spawn()
        .map_err(|e| DockForgeError::Sync(format!("执行 git 失败: {e}")))?;
    let mut stdout = BufReader::with_capacity(65536, child.stdout.take().expect("piped stdout"));
    let mut stderr = child.stderr.take().expect("piped stderr");
    let read = async {
        let mut record = Vec::new();
        loop {
            record.clear();
            if stdout.read_until(delimiter, &mut record).await? == 0 {
                return Ok::<_, DockForgeError>(Some(child.wait().await?));
            }
            if !consume(&record)? {
                // 短页可能在消费最后一条记录前已自然退出，Windows 此时无法再终止进程。
                if let Some(status) = child.try_wait()? {
                    return Ok(Some(status));
                }
                if let Err(err) = child.kill().await {
                    if let Some(status) = child.try_wait()? {
                        return Ok(Some(status));
                    }
                    return Err(err.into());
                }
                return Ok(None);
            }
        }
    };
    let drain = async {
        let mut errors = Vec::new();
        (&mut stderr).take(65536).read_to_end(&mut errors).await?;
        tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await?;
        Ok::<_, DockForgeError>(errors)
    };
    let (status, errors) = tokio::try_join!(read, drain)?;
    if status.is_some_and(|exit| !exit.success()) {
        return Err(DockForgeError::Sync(format!(
            "git {} 失败: {}",
            args.join(" "),
            String::from_utf8_lossy(&errors).trim()
        )));
    }
    Ok(())
}

pub(crate) async fn run_git_bytes(
    cwd: &Path,
    args: &[&str],
    auth_header: Option<&str>,
    extra_env: Option<&[(&str, &str)]>,
) -> Result<Vec<u8>> {
    let output = git_command(cwd, args, auth_header, extra_env)
        .output()
        .await
        .map_err(|e| DockForgeError::Sync(format!("执行 git 失败: {e}")))?;

    if !output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let combined = if stderr.trim().is_empty() {
            stdout.trim().to_string()
        } else {
            stderr.trim().to_string()
        };
        return Err(DockForgeError::Sync(format!(
            "git {} 失败: {}",
            args.join(" "),
            combined
        )));
    }
    Ok(output.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::InMemorySecretStore;
    use dockforge_core::GitProvider;
    use tempfile::tempdir;

    fn test_config(remote_url: String) -> SyncConfig {
        SyncConfig {
            provider: GitProvider::Gitea,
            remote_url,
            branch: "main".to_string(),
            username: "tester".to_string(),
            auth_mode: AuthMode::Ssh,
            include_env_stacks: Vec::new(),
            commit_author_name: Some("DockForge Test".to_string()),
            commit_author_email: Some("test@dockforge.local".to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn config_tokens_share_git_accounts_but_keep_s3_buckets_separate() {
        let engine = GitSyncEngine::new(Arc::new(InMemorySecretStore::default()));
        let mut config = test_config("https://example.org/demo.git".into());
        engine.save_token_for_config(&config, "git").unwrap();
        assert!(engine.has_token(&config.remote_url));

        config.provider = GitProvider::S3;
        config.s3_endpoint = "https://example.org/".into();
        config.s3_bucket = "one".into();
        assert!(!engine.has_token_for_config(&config));
        engine.save_token_for_config(&config, "s3").unwrap();
        assert!(engine.has_token_for_config(&config));
        config.s3_bucket = "two".into();
        assert!(!engine.has_token_for_config(&config));
        config.s3_bucket = "one".into();
        engine.save_token_for_config(&config, " ").unwrap();
        assert!(!engine.has_token_for_config(&config));
        assert!(engine.has_token(&config.remote_url));
    }

    #[tokio::test]
    async fn full_git_sync_push_clone_pull_and_ignores_env() {
        let remote_dir = tempdir().unwrap();
        run_git(
            remote_dir.path(),
            &["init", "--bare", "-b", "main"],
            None,
            None,
        )
        .await
        .unwrap();

        let lib_a = tempdir().unwrap();
        let lib_b = tempdir().unwrap();
        let store = Arc::new(InMemorySecretStore::default());
        let engine = GitSyncEngine::new(store);
        let cfg = test_config(remote_dir.path().to_string_lossy().into_owned());

        // 初始化 A 并写入 compose.yaml + .env
        let st = engine.init_or_connect(lib_a.path(), &cfg).await.unwrap();
        assert!(st.initialized);
        let stack_a = lib_a.path().join("rustfs");
        fs::create_dir_all(&stack_a).unwrap();
        fs::write(stack_a.join("compose.yaml"), "services:\n  rustfs: {}\n").unwrap();
        fs::write(stack_a.join(".env"), "SECRET=never_commit\n").unwrap();

        engine
            .commit_and_push(lib_a.path(), &cfg, "feat: add rustfs")
            .await
            .unwrap();

        // B 作为另一台设备连接同一远端，应自动拉下 compose.yaml 且不包含 .env
        let st_b = engine.init_or_connect(lib_b.path(), &cfg).await.unwrap();
        assert!(st_b.initialized);
        assert!(lib_b.path().join("rustfs").join("compose.yaml").exists());
        assert!(!lib_b.path().join("rustfs").join(".env").exists());

        // A 新增改动并推送，B pull 后应收到最新内容
        fs::write(
            stack_a.join("compose.yaml"),
            "services:\n  rustfs:\n    image: rustfs/rustfs:latest\n",
        )
        .unwrap();
        engine
            .commit_and_push(lib_a.path(), &cfg, "feat: update image")
            .await
            .unwrap();
        engine.pull(lib_b.path(), &cfg).await.unwrap();
        let updated = fs::read_to_string(lib_b.path().join("rustfs").join("compose.yaml")).unwrap();
        assert!(updated.contains("rustfs/rustfs:latest"));
    }

    #[test]
    fn rejects_embedded_credentials_in_url() {
        assert!(contains_embedded_credentials(
            "https://user:token@github.com/owner/repo.git"
        ));
        assert!(!contains_embedded_credentials(
            "https://github.com/owner/repo.git"
        ));
        assert!(!contains_embedded_credentials(
            "git@github.com:owner/repo.git"
        ));
    }
}
