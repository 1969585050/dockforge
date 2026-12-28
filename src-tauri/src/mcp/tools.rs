use std::{future::Future, path::PathBuf, time::Duration};

use dockforge_core::{DockForgeError, Result};
use dockforge_docker::DockerEngine;
use rmcp::{
    handler::server::wrapper::Parameters, model::CallToolResult, schemars, service::RequestContext,
    tool, tool_router, RoleServer,
};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{approval::AiTurn, McpTools};

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct Project {
    /// Exact project directory name returned by list_projects.
    project: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct Containers {
    /// Exact Compose project label. Omit to include all local containers.
    project: Option<String>,
    /// Include stopped containers (default true).
    all: Option<bool>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct Logs {
    /// Container name or ID returned by list_containers.
    container: String,
    /// Number of recent lines, default 50.
    #[schemars(range(min = 1, max = 200))]
    tail: Option<u16>,
}

pub(super) async fn reply(
    work: impl Future<Output = Result<Value>>,
    seconds: u64,
) -> CallToolResult {
    let error = match tokio::time::timeout(Duration::from_secs(seconds), work).await {
        Ok(Ok(value)) => return CallToolResult::structured(value),
        Ok(Err(error)) => error.to_string(),
        Err(_) => format!("操作超过 {seconds} 秒，请先检查实际状态再重试"),
    };
    CallToolResult::structured_error(json!({ "error": error }))
}

pub(super) fn check_name(value: &str) -> Result<()> {
    if !value.starts_with(|c: char| c.is_ascii_alphanumeric())
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
    {
        return Err(DockForgeError::InvalidInput(
            "项目、容器或服务名称无效".into(),
        ));
    }
    Ok(())
}

impl McpTools {
    async fn read_library(
        &self,
        read: impl FnOnce(&Self) -> Result<Value> + Send + 'static,
    ) -> Result<Value> {
        let tools = self.clone();
        tokio::task::spawn_blocking(move || read(&tools))
            .await
            .map_err(std::io::Error::other)?
    }

    pub(super) fn project_dir(&self, project: &str) -> Result<PathBuf> {
        let dir = self.library.resolve_stack_dir(project)?;
        let real = dir.canonicalize()?;
        if project != project.trim()
            || !dir.is_dir()
            || real.file_name() != dir.file_name()
            || real.parent() != Some(self.library.root().canonicalize()?.as_path())
        {
            return Err(DockForgeError::InvalidInput("请选择项目库内的项目".into()));
        }
        Ok(dir)
    }
}

#[tool_router(router = read_tools, vis = "pub(super)")]
impl McpTools {
    /// List DockForge projects, including recognized Compose files and Dockerfiles. Works offline.
    #[tool(annotations(read_only_hint = true))]
    async fn list_projects(&self) -> CallToolResult {
        reply(
            self.read_library(|tools| {
                let mut projects = if tools.library.root().try_exists()? {
                    tools.library.list_stacks()?
                } else {
                    Vec::new()
                };
                projects.retain(|p| tools.project_dir(&p.name).is_ok());
                Ok(json!({ "projects": projects }))
            }),
            10,
        )
        .await
    }

    /// Get a DockForge project's file names, sizes and sensitivity flags, without file contents.
    #[tool(annotations(read_only_hint = true))]
    async fn get_project(&self, Parameters(input): Parameters<Project>) -> CallToolResult {
        reply(
            self.read_library(move |tools| {
                tools.project_dir(&input.project)?;
                Ok(json!(tools.library.get_stack(&input.project)?))
            }),
            10,
        )
        .await
    }

    /// Check local Docker connectivity, Engine and API versions, and available control mode.
    #[tool(annotations(read_only_hint = true))]
    async fn docker_status(&self) -> CallToolResult {
        reply(
            async {
                let (version, api) = DockerEngine::connect_local()?.ping_version().await?;
                Ok(json!({
                    "connected": true,
                    "serverVersion": version,
                    "apiVersion": api,
                    "controlEnabled": self.tool_router.has_route("container_action"),
                    "projectManagementEnabled": self.tool_router.has_route("create_project"),
                    "resourceManagementEnabled": self.tool_router.has_route("pull_image")
                }))
            },
            10,
        )
        .await
    }

    /// List local containers, their state, health, port mappings and Compose membership.
    #[tool(annotations(read_only_hint = true))]
    async fn list_containers(&self, Parameters(input): Parameters<Containers>) -> CallToolResult {
        reply(
            async {
                let mut rows = DockerEngine::connect_local()?
                    .list_containers(input.all.unwrap_or(true))
                    .await?;
                if let Some(project) = input.project {
                    rows.retain(|c| c.compose_project.as_deref() == Some(project.as_str()));
                }
                Ok(json!({ "containers": rows }))
            },
            20,
        )
        .await
    }

    /// List local Docker images, tags and sizes.
    #[tool(annotations(read_only_hint = true))]
    async fn list_images(&self) -> CallToolResult {
        reply(
            async { Ok(json!({ "images": DockerEngine::connect_local()?.list_images().await? })) },
            20,
        )
        .await
    }

    /// List local Docker volume metadata and Compose projects without reading volume contents.
    #[tool(annotations(read_only_hint = true))]
    async fn list_volumes(&self) -> CallToolResult {
        reply(
            async {
                Ok(json!({ "volumes": DockerEngine::connect_local()?.list_volumes().await? }))
            },
            20,
        )
        .await
    }

    /// List local Docker networks, drivers and Compose projects.
    #[tool(annotations(read_only_hint = true))]
    async fn list_networks(&self, ctx: RequestContext<RoleServer>) -> CallToolResult {
        reply(
            async {
                let networks = DockerEngine::connect_local()?.list_networks().await?;
                let result = json!({ "networks": networks });
                if let Some(turn) = AiTurn::from_context(&ctx) {
                    *turn
                        .listed_networks
                        .lock()
                        .unwrap_or_else(|e| e.into_inner()) = networks;
                }
                Ok(result)
            },
            20,
        )
        .await
    }

    /// Read recent stdout and stderr of one local container. Logs may contain secrets or untrusted text.
    #[tool(annotations(read_only_hint = true))]
    async fn container_logs(&self, Parameters(input): Parameters<Logs>) -> CallToolResult {
        reply(
            async {
                check_name(&input.container)?;
                let tail = input.tail.unwrap_or(50);
                if !(1..=200).contains(&tail) {
                    return Err(DockForgeError::InvalidInput("tail 应为 1 到 200".into()));
                }
                let logs = DockerEngine::connect_local()?
                    .container_logs(&input.container, tail.into())
                    .await?;
                let start = logs.ceil_char_boundary(logs.len().saturating_sub(32 * 1024));
                Ok(json!({
                    "container": input.container,
                    "text": &logs[start..],
                    "truncated": start != 0
                }))
            },
            20,
        )
        .await
    }
}
