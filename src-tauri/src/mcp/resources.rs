use dockforge_core::DockForgeError;
use dockforge_docker::DockerEngine;
use rmcp::{
    handler::server::wrapper::Parameters, model::CallToolResult, schemars, tool, tool_router,
};
use serde::Deserialize;
use serde_json::json;

use super::{
    control::run_docker,
    tools::{check_name, reply},
    McpTools,
};

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct PullImage {
    /// One Docker registry image reference, for example nginx:alpine.
    image: String,
}

#[derive(Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
enum Resource {
    Image,
    Volume,
    Network,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RemoveResource {
    kind: Resource,
    /// Full image ID (sha256:...), volume name or full network ID from the respective list tool.
    target: String,
    /// Repeat the exact target to confirm removal of one resource.
    confirm_target: String,
}

#[tool_router(router = resource_tools, vis = "pub(super)")]
impl McpTools {
    /// Pull one named image from a registry into Docker. Does not start containers.
    #[tool(annotations(read_only_hint = false, destructive_hint = false))]
    async fn pull_image(&self, Parameters(input): Parameters<PullImage>) -> CallToolResult {
        reply(
            async {
                let image = input.image;
                if image.len() > 512
                    || !image.starts_with(|c: char| c.is_ascii_alphanumeric())
                    || !image
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-/:@".contains(&b))
                    || image.contains("://")
                    || image.contains("..")
                {
                    return Err(DockForgeError::InvalidInput(
                        "请提供单个镜像名和标签".into(),
                    ));
                }
                let _guard = self.begin_control()?;
                let args = ["pull".into(), "--".into(), image.clone()];
                run_docker(self.library.root().to_owned(), &args).await?;
                Ok(json!({"success":true, "image":image}))
            },
            240,
        )
        .await
    }

    /// Remove one unused Docker image, volume or network without force. Volume data is permanently lost.
    /// List the resource first. Only remove the exact target the user has authorized.
    #[tool(annotations(read_only_hint = false, destructive_hint = true))]
    async fn remove_resource(
        &self,
        Parameters(input): Parameters<RemoveResource>,
    ) -> CallToolResult {
        reply(
            async {
                let id = input.target;
                if id.is_empty() || id != input.confirm_target {
                    return Err(DockForgeError::InvalidInput("请核对要删除的资源".into()));
                }
                let _guard = self.begin_control()?;
                let app = self
                    .app
                    .as_ref()
                    .ok_or_else(|| DockForgeError::InvalidInput("需要本机确认".into()))?;
                super::desktop::request(
                    app,
                    "remove_resource",
                    &json!({"kind":input.kind,"target":id}),
                    false,
                )
                .await
                .map_err(DockForgeError::InvalidInput)?;
                let docker = DockerEngine::connect_local()?;
                let missing = || {
                    DockForgeError::NotFound(
                        "目标已变更，请重新列出资源并核对完整 ID 或卷名".into(),
                    )
                };
                match input.kind {
                    Resource::Image => {
                        if !docker.list_images().await?.iter().any(|i| i.id == id) {
                            return Err(missing());
                        }
                        docker.remove_image(&id, false).await?;
                    }
                    Resource::Volume => {
                        check_name(&id)?;
                        if !docker.list_volumes().await?.iter().any(|v| v.name == id) {
                            return Err(missing());
                        }
                        docker.remove_volume(&id, false).await?;
                    }
                    Resource::Network => {
                        if !docker.list_networks().await?.iter().any(|n| {
                            n.id == id && !matches!(n.name.as_str(), "bridge" | "host" | "none")
                        }) {
                            return Err(missing());
                        }
                        docker.remove_network(&id).await?;
                    }
                }
                Ok(json!({"success":true,"removed":id}))
            },
            225,
        )
        .await
    }
}
