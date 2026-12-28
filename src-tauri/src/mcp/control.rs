use std::{path::PathBuf, process::Stdio};

use dockforge_core::{ComposeAction, ContainerAction, DockForgeError, Result};
use dockforge_docker::{compose_command, DockerEngine};
use rmcp::{
    handler::server::wrapper::Parameters, model::CallToolResult, schemars, tool, tool_router,
};
use serde::Deserialize;
use serde_json::json;
use tauri::Manager;
use tokio::process::Command;

use super::{
    tools::{check_name, reply},
    McpTools,
};

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
enum ContainerOperation {
    Start,
    Stop,
    Restart,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct ContainerRequest {
    /// Exact local container ID or name from list_containers.
    container: String,
    action: ContainerOperation,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
enum ComposeOperation {
    Up,
    Pull,
    Stop,
    Restart,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct ComposeRequest {
    /// Exact DockForge project name from list_projects.
    project: String,
    /// Required when the project has multiple recognized Compose files.
    file: Option<String>,
    /// Single service name. Omit for the whole project.
    service: Option<String>,
    action: ComposeOperation,
}

// Resolve the CLI before entering the project so a local docker.exe cannot shadow it.
fn docker_cli() -> Result<PathBuf> {
    let executable = format!("docker{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(&executable))
        .find(|path| path.is_file())
        .ok_or_else(|| DockForgeError::NotFound("请将 Docker CLI 的安装目录加入 PATH".into()))
}

pub(super) async fn run_docker(dir: PathBuf, args: &[String]) -> Result<()> {
    // Match DockerEngine's local endpoint even when the user's CLI context is remote.
    #[cfg(windows)]
    let host = "npipe:////./pipe/docker_engine".to_owned();
    #[cfg(unix)]
    let host = std::env::var("DOCKER_HOST")
        .ok()
        .filter(|h| h.starts_with("unix://"))
        .unwrap_or_else(|| "unix:///var/run/docker.sock".into());

    let mut cmd = Command::new(docker_cli()?);
    cmd.arg("--host")
        .arg(host)
        .args(args)
        .env_remove("DOCKER_CONTEXT")
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let output = cmd.output().await?;
    if !output.status.success() {
        let start = output.stderr.len().saturating_sub(4096);
        let reason = String::from_utf8_lossy(&output.stderr[start..]);
        return Err(DockForgeError::Docker(format!(
            "Docker {}: {}",
            output.status,
            reason.trim()
        )));
    }
    Ok(())
}

impl McpTools {
    async fn compose_command(&self, input: &ComposeRequest) -> Result<(PathBuf, Vec<String>)> {
        check_name(&input.project)?;
        let dir = self.project_dir(&input.project)?;
        let files = self
            .library
            .get_stack(&input.project)?
            .summary
            .compose_files;
        let file = match (&input.file, files.as_slice()) {
            (Some(name), _) if files.contains(name) => name,
            (None, [only]) => only,
            _ => {
                return Err(DockForgeError::InvalidInput(
                    "请从 get_project 返回的 composeFiles 中指定一个文件".into(),
                ))
            }
        };
        if dir.join(file).canonicalize()?.parent() != Some(dir.canonicalize()?.as_path()) {
            return Err(DockForgeError::SecurityViolation(
                "Compose 文件超出项目目录".into(),
            ));
        }
        if let Some(service) = &input.service {
            check_name(service)?;
        }
        let action = match input.action {
            ComposeOperation::Up => ComposeAction::Up,
            ComposeOperation::Pull => ComposeAction::Pull,
            ComposeOperation::Stop => ComposeAction::Stop,
            ComposeOperation::Restart => ComposeAction::Restart,
        };
        // 桌面端可以在 MCP 服务运行期间更改运行目录。
        let current;
        let library = if let Some(app) = &self.app {
            current = app.state::<crate::AppState>().library().await;
            if current.root() != self.library.root() {
                return Err(DockForgeError::InvalidInput(
                    "项目库已切换，请重新启动 MCP 服务".into(),
                ));
            }
            &current
        } else {
            self.library.as_ref()
        };
        compose_command(
            library,
            &input.project,
            Some(file),
            action,
            input.service.as_deref(),
        )
    }
}

#[tool_router(router = control_tools, vis = "pub(super)")]
impl McpTools {
    /// Start, stop or restart an existing local container. Confirm the target and action with the user.
    #[tool(annotations(read_only_hint = false, destructive_hint = true))]
    async fn container_action(
        &self,
        Parameters(input): Parameters<ContainerRequest>,
    ) -> CallToolResult {
        reply(
            async {
                check_name(&input.container)?;
                let _guard = self.begin_control()?;
                let action = match input.action {
                    ContainerOperation::Start => ContainerAction::Start,
                    ContainerOperation::Stop => ContainerAction::Stop,
                    ContainerOperation::Restart => ContainerAction::Restart,
                };
                let docker = DockerEngine::connect_local()?;
                let target = docker
                    .list_containers(true)
                    .await?
                    .into_iter()
                    .find(|c| c.id == input.container || c.name == input.container)
                    .ok_or_else(|| DockForgeError::NotFound("请使用容器全名或完整 ID".into()))?;
                docker
                    .container_action(&target.id, action, false, false)
                    .await?;
                Ok(json!({ "container": target.name, "action": action, "success": true }))
            },
            45,
        )
        .await
    }

    /// Run up -d, pull, stop or restart for a trusted DockForge project or one service.
    /// Up may build images and recreate containers. Confirm the target and action with the user.
    #[tool(annotations(read_only_hint = false, destructive_hint = true))]
    async fn compose_action(
        &self,
        Parameters(input): Parameters<ComposeRequest>,
    ) -> CallToolResult {
        reply(
            async {
                let (dir, args) = self.compose_command(&input).await?;
                let _guard = self.begin_control()?;
                run_docker(dir, &args).await?;
                Ok(json!({ "success": true, "args": args }))
            },
            240,
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[tokio::test]
    async fn compose_only_runs_discovered_files_and_literal_service_names() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("demo");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("compose.yaml"), "services: {}").unwrap();
        let app = McpTools::new(
            dockforge_core::TemplateLibraryManager::new(root.path()),
            crate::mcp::McpStatus {
                allow_control: true,
                ..Default::default()
            },
            None,
        );
        let mut req = ComposeRequest {
            project: "demo".into(),
            file: None,
            service: Some("api".into()),
            action: ComposeOperation::Up,
        };
        let (cwd, args) = app.compose_command(&req).await.unwrap();
        assert_eq!(cwd, dir);
        assert_eq!(
            args,
            [
                "compose",
                "-f",
                "compose.yaml",
                "-p",
                "demo",
                "up",
                "-d",
                "--",
                "api"
            ]
        );
        fs::write(dir.join("docker-compose.yml"), "services: {}").unwrap();
        assert!(app.compose_command(&req).await.is_err());
        req.file = Some("../compose.yaml".into());
        assert!(app.compose_command(&req).await.is_err());
        req.file = Some("docker-compose.yml".into());
        assert!(app.compose_command(&req).await.is_ok());
        for bad in ["", "--force-recreate", "api web", "api;echo"] {
            req.service = Some(bad.into());
            assert!(app.compose_command(&req).await.is_err());
        }
    }
}
