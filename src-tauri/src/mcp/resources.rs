use dockforge_core::{ContainerInfo, DockForgeError, ImageInfo};
use dockforge_docker::DockerEngine;
use rmcp::{
    handler::server::wrapper::Parameters, model::CallToolResult, schemars, service::RequestContext,
    tool, tool_router, RoleServer,
};
use serde::Deserialize;
use serde_json::json;
use std::collections::HashSet;

use super::{
    approval::AiTurn,
    control::run_docker,
    tools::{check_name, reply},
    McpTools,
};

fn unused_untagged(images: &[ImageInfo], containers: &[ContainerInfo]) -> HashSet<String> {
    let used: HashSet<_> = containers.iter().map(|c| c.image_id.as_str()).collect();
    images
        .iter()
        .filter(|image| {
            !image.id.is_empty()
                && image.containers <= 0
                && !used.contains(image.id.as_str())
                && image.repo_tags.iter().all(|tag| tag == "<none>:<none>")
        })
        .map(|image| image.id.clone())
        .collect()
}

async fn eligible_images(docker: &DockerEngine) -> dockforge_core::Result<HashSet<String>> {
    let (images, containers) =
        tokio::try_join!(docker.list_images(), docker.list_containers(true))?;
    Ok(unused_untagged(&images, &containers))
}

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
        ctx: RequestContext<RoleServer>,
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
                let docker = DockerEngine::connect_local()?;
                let turn = AiTurn::from_context(&ctx);
                let image = matches!(input.kind, Resource::Image);
                let granted = image && turn.is_some_and(|t| t.allows_image(&id));
                if !granted {
                    let candidates = if image && turn.is_some_and(AiTurn::can_offer_images) {
                        // 无法核实所有容器时退回逐项确认。
                        eligible_images(&docker).await.unwrap_or_default()
                    } else {
                        HashSet::new()
                    };
                    let count = if candidates.contains(&id) {
                        candidates.len()
                    } else {
                        0
                    };
                    let decision = super::desktop::request(
                        app,
                        "remove_resource",
                        &json!({"kind":input.kind,"target":id}),
                        false,
                        turn,
                        count,
                    )
                    .await
                    .map_err(DockForgeError::InvalidInput)?;
                    if count > 1 && decision["allowImages"] == true {
                        if let Some(turn) = turn {
                            turn.allow_images(candidates);
                        }
                    }
                }
                if turn.is_some_and(|t| t.cancelled.is_cancelled()) {
                    return Err(DockForgeError::InvalidInput("本轮授权已结束".into()));
                }
                let missing = || {
                    DockForgeError::NotFound(
                        "目标已变更，请重新列出资源并核对完整 ID 或卷名".into(),
                    )
                };
                match input.kind {
                    Resource::Image => {
                        // 临时授权只允许快照中的镜像，删除前再次检查标签以及已停止容器的引用。
                        if turn.is_some_and(|t| t.allows_image(&id)) {
                            if !eligible_images(&docker).await?.contains(&id) {
                                return Err(DockForgeError::InvalidInput(
                                    "镜像标签或容器引用已变化，已停止清理".into(),
                                ));
                            }
                        } else if !docker.list_images().await?.iter().any(|i| i.id == id) {
                            return Err(missing());
                        }
                        if turn.is_some_and(|t| t.cancelled.is_cancelled()) {
                            return Err(DockForgeError::InvalidInput("本轮授权已结束".into()));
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

#[cfg(test)]
#[test]
fn cleanup_excludes_tagged_and_referenced_images() {
    let img = |id: &str, tags: &[&str], containers| ImageInfo {
        id: id.to_owned(),
        short_id: id.to_owned(),
        repo_tags: tags.iter().map(|s| s.to_string()).collect(),
        size: 123,
        created: 1,
        containers,
    };
    let images = [
        img("untagged", &[], -1),
        img("none", &["<none>:<none>"], 0),
        img("tagged", &["demo:v1"], 0),
        img("in-use", &[], 1),
        img("stopped", &[], -1),
    ];
    let stopped: ContainerInfo = serde_json::from_value(json!({
        "id":"id","shortId":"id","name":"stopped","image":"demo","imageId":"stopped",
        "status":"Exited","state":"exited","created":0,"ports":[]
    }))
    .unwrap();
    assert_eq!(
        unused_untagged(&images, &[stopped]),
        HashSet::from(["untagged".into(), "none".into()])
    );
}
