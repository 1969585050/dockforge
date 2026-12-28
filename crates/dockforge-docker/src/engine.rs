use std::collections::HashMap;

use bollard::container::{
    ListContainersOptions, LogsOptions, PruneContainersOptions, RemoveContainerOptions,
    RestartContainerOptions, StartContainerOptions, StopContainerOptions,
};
use bollard::image::{ListImagesOptions, PruneImagesOptions, RemoveImageOptions};
use bollard::network::{ListNetworksOptions, PruneNetworksOptions};
use bollard::volume::{ListVolumesOptions, PruneVolumesOptions, RemoveVolumeOptions};
use bollard::Docker;
use dockforge_core::{
    ContainerAction, ContainerInfo, ContainerMount, ContainerNetwork, DockForgeError,
    DockerOverview, ImageInfo, NetworkInfo, PortMapping, ProjectLogLine, PruneReport, Result,
    VolumeInfo,
};
use futures_util::{stream, StreamExt};

mod connection;

#[derive(Clone)]
pub struct DockerEngine {
    client: Docker,
}

// Bollard 的克隆共享底层客户端。只在初始化或断线后替换客户端。
static LOCAL_ENGINE: std::sync::Mutex<Option<DockerEngine>> = std::sync::Mutex::new(None);

impl DockerEngine {
    pub fn connect_local() -> Result<Self> {
        let mut slot = LOCAL_ENGINE.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(engine) = slot.as_ref() {
            return Ok(engine.clone());
        }
        let client = Docker::connect_with_local_defaults()
            .map_err(|e| DockForgeError::Docker(format!("连接本机 Docker 失败: {e}")))?;
        let engine = Self { client };
        *slot = Some(engine.clone());
        Ok(engine)
    }

    pub async fn ping_version(&self) -> Result<(String, String)> {
        let ver = self.client.version().await.map_err(|e| {
            LOCAL_ENGINE
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .take();
            DockForgeError::Docker(format!("无法访问 Docker Engine: {e}"))
        })?;
        Ok((
            ver.version.unwrap_or_else(|| "unknown".to_string()),
            ver.api_version.unwrap_or_else(|| "unknown".to_string()),
        ))
    }

    pub async fn overview(&self) -> DockerOverview {
        match self.ping_version().await {
            Ok((server_version, api_version)) => {
                let (containers, images, volumes, networks) = tokio::join!(
                    self.list_containers(true),
                    self.list_images(),
                    self.list_volumes(),
                    self.list_networks(),
                );
                DockerOverview {
                    connected: true,
                    server_version: Some(server_version),
                    api_version: Some(api_version),
                    error: None,
                    containers: containers.unwrap_or_default(),
                    images: images.unwrap_or_default(),
                    volumes: volumes.unwrap_or_default(),
                    networks: networks.unwrap_or_default(),
                }
            }
            Err(err) => DockerOverview {
                connected: false,
                server_version: None,
                api_version: None,
                error: Some(err.to_string()),
                containers: Vec::new(),
                images: Vec::new(),
                volumes: Vec::new(),
                networks: Vec::new(),
            },
        }
    }

    pub async fn list_containers(&self, all: bool) -> Result<Vec<ContainerInfo>> {
        self.containers_with_labels(all, Vec::new()).await
    }

    async fn containers_with_labels(
        &self,
        all: bool,
        labels: Vec<String>,
    ) -> Result<Vec<ContainerInfo>> {
        let opts = ListContainersOptions::<String> {
            all,
            filters: if labels.is_empty() {
                HashMap::new()
            } else {
                HashMap::from([("label".to_owned(), labels)])
            },
            ..Default::default()
        };
        let rows = self
            .client
            .list_containers(Some(opts))
            .await
            .map_err(|e| DockForgeError::Docker(format!("读取容器列表失败: {e}")))?;

        let mut list: Vec<ContainerInfo> = rows
            .into_iter()
            .map(|c| {
                let id = c.id.unwrap_or_default();
                let short_id = short_id(&id);
                let name = c
                    .names
                    .and_then(|n| n.into_iter().next())
                    .map(|n| n.trim_start_matches('/').to_string())
                    .unwrap_or_else(|| short_id.clone());
                let labels = c.labels.unwrap_or_default();
                let compose_project = labels.get("com.docker.compose.project").cloned();
                let compose_service = labels.get("com.docker.compose.service").cloned();
                let status = c.status.unwrap_or_default();
                let health = extract_health_from_status(&status);
                let ports = c
                    .ports
                    .unwrap_or_default()
                    .into_iter()
                    .map(|p| PortMapping {
                        ip: p.ip,
                        private_port: p.private_port,
                        public_port: p.public_port,
                        protocol: p
                            .typ
                            .map(|t| format!("{t:?}").to_lowercase())
                            .unwrap_or_else(|| "tcp".to_string()),
                    })
                    .collect();

                let mut networks: Vec<_> = c
                    .network_settings
                    .and_then(|settings| settings.networks)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|(name, endpoint)| ContainerNetwork {
                        id: endpoint.network_id.unwrap_or_default(),
                        name,
                        addresses: [endpoint.ip_address, endpoint.global_ipv6_address]
                            .into_iter()
                            .flatten()
                            .filter(|ip| !ip.is_empty())
                            .collect(),
                    })
                    .collect();
                networks.sort_by(|a, b| a.name.cmp(&b.name));

                ContainerInfo {
                    id,
                    network_mode: c.host_config.and_then(|cfg| cfg.network_mode),
                    image_id: c.image_id.unwrap_or_default(),
                    networks,
                    short_id,
                    name,
                    image: c.image.unwrap_or_default(),
                    state: c.state.unwrap_or_else(|| "unknown".to_string()),
                    status,
                    health,
                    compose_project,
                    compose_service,
                    compose_working_dir: labels
                        .get("com.docker.compose.project.working_dir")
                        .cloned(),
                    compose_config_files: labels
                        .get("com.docker.compose.project.config_files")
                        .into_iter()
                        .flat_map(|paths| paths.split(','))
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .collect(),
                    mounts: c
                        .mounts
                        .unwrap_or_default()
                        .into_iter()
                        .filter_map(|mount| {
                            Some(ContainerMount {
                                kind: mount.typ.map(|t| t.to_string()).unwrap_or_default(),
                                source: mount
                                    .name
                                    .filter(|s| !s.is_empty())
                                    .or(mount.source)
                                    .unwrap_or_default(),
                                destination: mount.destination?,
                                writable: mount.rw,
                            })
                        })
                        .collect(),
                    ports,
                    created: c.created.unwrap_or(0),
                }
            })
            .collect();

        list.sort_by_key(|a| a.name.to_lowercase());
        Ok(list)
    }

    pub async fn container_action(
        &self,
        id: &str,
        action: ContainerAction,
        force: bool,
        remove_volumes: bool,
    ) -> Result<()> {
        match action {
            ContainerAction::Start => self
                .client
                .start_container(id, None::<StartContainerOptions<String>>)
                .await
                .map_err(|e| DockForgeError::Docker(format!("启动容器失败: {e}")))?,
            ContainerAction::Stop => self
                .client
                .stop_container(id, Some(StopContainerOptions { t: 10 }))
                .await
                .map_err(|e| DockForgeError::Docker(format!("停止容器失败: {e}")))?,
            ContainerAction::Restart => self
                .client
                .restart_container(id, Some(RestartContainerOptions { t: 10 }))
                .await
                .map_err(|e| DockForgeError::Docker(format!("重启容器失败: {e}")))?,
            ContainerAction::Remove => self
                .client
                .remove_container(
                    id,
                    Some(RemoveContainerOptions {
                        force,
                        v: remove_volumes,
                        ..Default::default()
                    }),
                )
                .await
                .map_err(|e| DockForgeError::Docker(format!("删除容器失败: {e}")))?,
        }
        Ok(())
    }

    pub async fn inspect_container(&self, id: &str) -> Result<String> {
        let info = self
            .client
            .inspect_container(id, None)
            .await
            .map_err(|e| DockForgeError::Docker(format!("获取容器详情失败: {e}")))?;
        Ok(serde_json::to_string_pretty(&info)?)
    }

    pub async fn container_logs(&self, id: &str, tail: usize) -> Result<String> {
        let opts = LogsOptions::<String> {
            stdout: true,
            stderr: true,
            timestamps: false,
            tail: tail.to_string(),
            ..Default::default()
        };
        let mut stream = self.client.logs(id, Some(opts));
        let mut out = String::new();
        while let Some(item) = stream.next().await {
            match item {
                Ok(chunk) => out.push_str(&chunk.to_string()),
                Err(e) => {
                    return Err(DockForgeError::Docker(format!("读取容器日志失败: {e}")));
                }
            }
        }
        Ok(out)
    }

    pub async fn compose_project_logs(
        &self,
        project: &str,
        tail_per_container: usize,
    ) -> Result<Vec<ProjectLogLine>> {
        self.compose_service_logs(project, None, tail_per_container)
            .await
    }

    pub async fn compose_service_logs(
        &self,
        project: &str,
        service: Option<&str>,
        tail_per_container: usize,
    ) -> Result<Vec<ProjectLogLine>> {
        let mut labels = vec![format!("com.docker.compose.project={project}")];
        if let Some(name) = service {
            labels.push(format!("com.docker.compose.service={name}"));
        }
        let containers = self.containers_with_labels(true, labels).await?;
        let matched = containers.into_iter().filter(|c| {
            c.compose_project.as_deref() == Some(project)
                && (service.is_none() || c.compose_service.as_deref() == service)
        });
        // 有界并发，按容器原顺序合并。某个容器退出时仍显示其余容器的日志。
        let mut logs = stream::iter(matched)
            .map(|container| async move {
                let text = self.container_logs(&container.id, tail_per_container).await;
                (container, text)
            })
            .buffered(4);
        let mut lines = Vec::new();
        while let Some((c, result)) = logs.next().await {
            if let Ok(text) = result {
                for raw in text.lines() {
                    let clean = raw.trim_end_matches('\r');
                    if !clean.is_empty() {
                        lines.push(ProjectLogLine {
                            container_id: c.id.clone(),
                            container_name: c.name.clone(),
                            line: clean.to_string(),
                        });
                    }
                }
            }
        }
        Ok(lines)
    }

    pub async fn list_images(&self) -> Result<Vec<ImageInfo>> {
        let opts = ListImagesOptions::<String> {
            all: true,
            ..Default::default()
        };
        let rows = self
            .client
            .list_images(Some(opts))
            .await
            .map_err(|e| DockForgeError::Docker(format!("读取镜像列表失败: {e}")))?;

        let mut list: Vec<ImageInfo> = rows
            .into_iter()
            .map(|img| {
                let raw_id = img.id;
                let cleaned = raw_id.trim_start_matches("sha256:").to_string();
                let short_id = short_id(&cleaned);
                ImageInfo {
                    id: raw_id,
                    short_id,
                    repo_tags: img.repo_tags,
                    size: img.size,
                    created: img.created,
                    containers: img.containers,
                }
            })
            .collect();

        list.sort_by_key(|a| {
            a.repo_tags
                .first()
                .map(String::as_str)
                .unwrap_or("<none>")
                .to_lowercase()
        });
        Ok(list)
    }

    pub async fn export_images(
        &self,
        ids: &[String],
        path: &std::path::Path,
        progress: impl FnMut(u64),
    ) -> Result<()> {
        let images = self.list_images().await?;
        let refs = crate::archive::image_refs(ids, &images)?;
        crate::archive::write_archive(path, self.client.export_images(&refs), progress).await
    }

    pub async fn load_archive(
        &self,
        path: &std::path::Path,
        progress: impl FnMut(u64) + Send + 'static,
    ) -> Result<()> {
        crate::archive::load_archive(&self.client, path, progress).await
    }

    pub async fn remove_image(&self, id: &str, force: bool) -> Result<()> {
        self.client
            .remove_image(
                id,
                Some(RemoveImageOptions {
                    force,
                    // 普通删除仅处理选中的 ID，保留未选中的无标签父镜像。
                    noprune: !force,
                }),
                None,
            )
            .await
            .map_err(|e| DockForgeError::Docker(format!("删除镜像失败: {e}")))?;
        Ok(())
    }

    pub async fn list_volumes(&self) -> Result<Vec<VolumeInfo>> {
        let opts = ListVolumesOptions::<String>::default();
        let resp = self
            .client
            .list_volumes(Some(opts))
            .await
            .map_err(|e| DockForgeError::Docker(format!("读取数据卷列表失败: {e}")))?;

        let mut list: Vec<VolumeInfo> = resp
            .volumes
            .unwrap_or_default()
            .into_iter()
            .map(|v| {
                let compose_project = v.labels.get("com.docker.compose.project").cloned();
                VolumeInfo {
                    name: v.name,
                    driver: v.driver,
                    mountpoint: v.mountpoint,
                    created_at: v.created_at,
                    compose_project,
                }
            })
            .collect();

        list.sort_by_key(|a| a.name.to_lowercase());
        Ok(list)
    }

    pub async fn remove_volume(&self, name: &str, force: bool) -> Result<()> {
        self.client
            .remove_volume(name, Some(RemoveVolumeOptions { force }))
            .await
            .map_err(|e| DockForgeError::Docker(format!("删除数据卷失败: {e}")))?;
        Ok(())
    }

    pub async fn list_networks(&self) -> Result<Vec<NetworkInfo>> {
        let opts = ListNetworksOptions::<String>::default();
        let rows = self
            .client
            .list_networks(Some(opts))
            .await
            .map_err(|e| DockForgeError::Docker(format!("读取网络列表失败: {e}")))?;

        let mut list: Vec<NetworkInfo> = rows
            .into_iter()
            .map(|n| {
                let connectable = connection::connectable(&n);
                let id = n.id.unwrap_or_default();
                let short_id = short_id(&id);
                let labels = n.labels.unwrap_or_default();
                let ipam = n.ipam.and_then(|pool| pool.config).unwrap_or_default();
                NetworkInfo {
                    id,
                    short_id,
                    name: n.name.unwrap_or_default(),
                    driver: n.driver.unwrap_or_default(),
                    scope: n.scope.unwrap_or_default(),
                    internal: n.internal.unwrap_or(false),
                    subnets: ipam.iter().filter_map(|cfg| cfg.subnet.clone()).collect(),
                    gateways: ipam.into_iter().filter_map(|cfg| cfg.gateway).collect(),
                    compose_project: labels.get("com.docker.compose.project").cloned(),
                    compose_network: labels.get("com.docker.compose.network").cloned(),
                    connectable,
                }
            })
            .collect();

        list.sort_by_key(|a| a.name.to_lowercase());
        Ok(list)
    }

    pub async fn remove_network(&self, id: &str) -> Result<()> {
        if id.is_empty()
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return Err(DockForgeError::InvalidInput("网络 ID 无效".into()));
        }
        let network = self
            .client
            .inspect_network::<String>(id, None)
            .await
            .map_err(|e| DockForgeError::Docker(format!("无法检查要删除的网络：{e}")))?;
        if matches!(network.name.as_deref(), Some("bridge" | "host" | "none"))
            || network.ingress == Some(true)
        {
            return Err(DockForgeError::InvalidInput(
                "不能删除 Docker 内置网络".into(),
            ));
        }
        if network.containers.is_some_and(|c| !c.is_empty()) {
            return Err(DockForgeError::InvalidInput(
                "网络仍有容器使用，请先断开连接".into(),
            ));
        }
        let actual_id = network
            .id
            .filter(|s| !s.is_empty())
            .ok_or_else(|| DockForgeError::InvalidInput("未找到网络 ID".into()))?;
        self.client
            .remove_network(&actual_id)
            .await
            .map_err(|e| DockForgeError::Docker(format!("删除网络失败: {e}")))?;
        Ok(())
    }

    pub async fn prune_resources(&self, prune_volumes: bool) -> Result<PruneReport> {
        let mut report = PruneReport::default();

        let c_res = self
            .client
            .prune_containers(Some(PruneContainersOptions::<String>::default()))
            .await
            .map_err(|e| DockForgeError::Docker(format!("清理容器失败: {e}")))?;
        report.containers_deleted = c_res.containers_deleted.map(|v| v.len()).unwrap_or(0);
        report.space_reclaimed += c_res.space_reclaimed.unwrap_or(0).max(0) as u64;

        let mut img_filters = HashMap::new();
        img_filters.insert("dangling".to_string(), vec!["true".to_string()]);
        let i_res = self
            .client
            .prune_images(Some(PruneImagesOptions {
                filters: img_filters,
            }))
            .await
            .map_err(|e| DockForgeError::Docker(format!("清理悬空镜像失败: {e}")))?;
        report.images_deleted = i_res.images_deleted.map(|v| v.len()).unwrap_or(0);
        report.space_reclaimed += i_res.space_reclaimed.unwrap_or(0).max(0) as u64;

        if prune_volumes {
            let v_res = self
                .client
                .prune_volumes(Some(PruneVolumesOptions::<String>::default()))
                .await
                .map_err(|e| DockForgeError::Docker(format!("清理数据卷失败: {e}")))?;
            report.volumes_deleted = v_res.volumes_deleted.map(|v| v.len()).unwrap_or(0);
            report.space_reclaimed += v_res.space_reclaimed.unwrap_or(0).max(0) as u64;
        }

        let n_res = self
            .client
            .prune_networks(Some(PruneNetworksOptions::<String>::default()))
            .await
            .map_err(|e| DockForgeError::Docker(format!("清理网络失败: {e}")))?;
        report.networks_deleted = n_res.networks_deleted.map(|v| v.len()).unwrap_or(0);

        Ok(report)
    }
}

fn short_id(id: &str) -> String {
    id.chars().take(12).collect()
}

fn extract_health_from_status(status: &str) -> Option<String> {
    let lower = status.to_lowercase();
    if lower.contains("(healthy)") {
        Some("healthy".to_string())
    } else if lower.contains("(unhealthy)") {
        Some("unhealthy".to_string())
    } else if lower.contains("(health: starting)") {
        Some("starting".to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    async fn local_fixture() -> (DockerEngine, TcpListener) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let client = Docker::connect_with_http(&address, 8, bollard::API_DEFAULT_VERSION).unwrap();
        (DockerEngine { client }, listener)
    }

    async fn request(listener: &TcpListener) -> (String, TcpStream) {
        let (mut socket, _) =
            tokio::time::timeout(std::time::Duration::from_secs(8), listener.accept())
                .await
                .unwrap()
                .unwrap();
        let mut bytes = Vec::new();
        let end = loop {
            if let Some(index) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                break index + 4;
            }
            assert!(socket.read_buf(&mut bytes).await.unwrap() > 0);
        };
        let size = String::from_utf8_lossy(&bytes[..end])
            .lines()
            .find_map(|line| {
                let (header, value) = line.split_once(':')?;
                header
                    .eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse::<usize>().unwrap())
            })
            .unwrap_or(0);
        while bytes.len() < end + size {
            assert!(socket.read_buf(&mut bytes).await.unwrap() > 0);
        }
        (String::from_utf8(bytes).unwrap(), socket)
    }

    async fn respond(mut socket: TcpStream, status: u16, body: &str) {
        let response = format!("HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        socket.write_all(response.as_bytes()).await.unwrap();
    }

    #[tokio::test]
    async fn ordinary_image_removal_does_not_force_or_prune_parents() {
        let (engine, listener) = local_fixture().await;
        let server = async {
            let (head, socket) = request(&listener).await;
            let line = head.lines().next().unwrap();
            assert!(line.starts_with("DELETE ") && line.contains("/images/selected?"));
            assert!(line.contains("force=false") && line.contains("noprune=true"));
            respond(socket, 409, r#"{"message":"image in use"}"#).await;
        };
        let (_, result) = tokio::join!(server, engine.remove_image("selected", false));
        assert!(result.unwrap_err().to_string().contains("image in use"));
    }

    #[tokio::test]
    async fn archive_load_streams_to_local_engine_and_handles_daemon_errors() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("镜像 包.TAR.GZ");
        std::fs::write(&path, b"image-fixture").unwrap();
        for (body, success) in [
            (r#"{"stream":"Loaded image: demo:1\n"}"#, true),
            (r#"{"error":"bad manifest"}"#, false),
            (r#"{"errorDetail":{"message":"bad archive"}}"#, false),
            ("", false),
        ] {
            let (engine, listener) = local_fixture().await;
            let server = async {
                let (head, mut socket) = request(&listener).await;
                assert!(head.starts_with("POST ") && head.contains("/images/load?"));
                let mut data = head.into_bytes();
                while !data.ends_with(b"\r\n0\r\n\r\n") {
                    assert!(socket.read_buf(&mut data).await.unwrap() > 0);
                }
                assert!(String::from_utf8(data).unwrap().contains("image-fixture"));
                respond(socket, 200, body).await;
            };
            let (tx, mut rx) = tokio::sync::mpsc::channel(1);
            let upload = engine.load_archive(&path, move |bytes| tx.try_send(bytes).unwrap());
            let (_, result) = tokio::time::timeout(std::time::Duration::from_secs(10), async {
                tokio::join!(server, upload)
            })
            .await
            .unwrap();
            assert_eq!(result.is_ok(), success, "{result:?}");
            assert_eq!(rx.try_recv().unwrap(), 13);
        }
    }

    #[derive(PartialEq, Eq, Clone, Copy)]
    enum Scenario {
        Success,
        AlreadyJoined,
        Rejected,
        Conflict,
        Stale,
        ChangedId,
        Missing,
    }

    async fn check_connection(disconnect: bool, scenario: Scenario) {
        use dockforge_core::{
            ComposeNetworkEdit, NetworkConnectionRequest, TemplateLibraryManager,
        };
        use std::fs;
        use Scenario::*;
        let (engine, listener) = local_fixture().await;
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("demo");
        fs::create_dir(&project).unwrap();
        let path = project.join("compose.yaml");
        let before = "services:\n  app:\n    image: test\n";
        let after = "services:\n  app:\n    image: test\n    networks: [default, shared]\nnetworks:\n  shared: {external: true}\n";
        let (original, content) = if disconnect {
            (after, before)
        } else {
            (before, after)
        };
        let on_disk = if scenario == Stale {
            "edited"
        } else {
            original
        };
        fs::write(&path, on_disk).unwrap();
        let change = NetworkConnectionRequest {
            disconnect,
            container_id: "c1".into(),
            network_id: "n2".into(),
            network_name: "shared".into(),
            compose: Some(ComposeNetworkEdit {
                stack: "demo".into(),
                service: "app".into(),
                file: "compose.yaml".into(),
                original: original.into(),
                content: content.into(),
            }),
        };
        let server = async {
            let mut endpoints = serde_json::json!({"demo_default":{"NetworkID":"n1"}});
            if scenario == AlreadyJoined || (disconnect && scenario != Missing) {
                endpoints["shared"] = serde_json::json!({
                    "NetworkID": if scenario == ChangedId {"old"} else {"n2"}, "Aliases":["custom"],
                    "IPAMConfig":{"IPv4Address":"10.2.0.4"}
                });
            }
            let container = serde_json::json!({"Id":"c1","Config":{"Labels":{
                "com.docker.compose.project":"demo","com.docker.compose.service":"app"
            }},"HostConfig":{"NetworkMode":"demo_default"},"NetworkSettings":{"Networks":endpoints}});
            for _ in 0..2 {
                let (get, socket) = request(&listener).await;
                if get.contains("/containers/c1/json") {
                    respond(socket, 200, &container.to_string()).await;
                } else {
                    assert!(get.contains("/networks/n2"));
                    respond(
                        socket,
                        200,
                        r#"{"Id":"n2","Name":"shared","Driver":"bridge","Scope":"local"}"#,
                    )
                    .await;
                }
            }
            if matches!(scenario, AlreadyJoined | Stale | ChangedId | Missing) {
                return;
            }
            for rollback in [false, true] {
                let (post, socket) = request(&listener).await;
                let body: serde_json::Value =
                    serde_json::from_str(post.split_once("\r\n\r\n").unwrap().1).unwrap();
                assert_eq!(body["Container"], "c1");
                if disconnect != rollback {
                    assert!(post.contains("/networks/n2/disconnect"));
                    assert_eq!(body["Force"], false);
                } else {
                    assert!(post.contains("/networks/n2/connect"));
                    assert_eq!(
                        body["EndpointConfig"]["Aliases"][0],
                        if rollback { "custom" } else { "app" }
                    );
                    if rollback {
                        assert_eq!(
                            body["EndpointConfig"]["IPAMConfig"]["IPv4Address"],
                            "10.2.0.4"
                        );
                    }
                }
                if !rollback {
                    assert_eq!(fs::read_to_string(&path).unwrap(), original);
                    if scenario == Conflict {
                        fs::write(&path, "edited").unwrap();
                    }
                }
                if scenario == Rejected {
                    respond(socket, 500, r#"{"message":"rejected"}"#).await;
                } else {
                    respond(socket, 200, "").await;
                }
                if scenario != Conflict {
                    break;
                }
            }
        };
        let (result, ()) = tokio::join!(
            engine.update_network_connection(TemplateLibraryManager::new(tmp.path()), change),
            server
        );
        let expected = match scenario {
            Success | AlreadyJoined => {
                assert_eq!(result.unwrap(), scenario == Success);
                content
            }
            Conflict => {
                let reason = result.unwrap_err().to_string();
                assert!(
                    reason.contains(if disconnect {
                        "重新连接"
                    } else {
                        "已撤销"
                    }),
                    "{reason}"
                );
                "edited"
            }
            _ => {
                assert!(result.is_err());
                on_disk
            }
        };
        assert_eq!(fs::read_to_string(&path).unwrap(), expected);
        assert_eq!(fs::read_dir(project).unwrap().count(), 1);
    }

    #[tokio::test]
    async fn creates_bridge_with_optional_ipam_and_only_deletes_unused_networks() {
        let (engine, listener) = local_fixture().await;
        let create =
            |subnet: Option<&str>, gateway: Option<&str>| dockforge_core::CreateNetworkRequest {
                name: "test-net".into(),
                subnet: subnet.map(String::from),
                gateway: gateway.map(String::from),
                internal: true,
            };
        for invalid in [
            create(None, Some("10.0.0.1")),
            create(Some("10.0.0.1/16"), None),
            create(Some("10.0.0.0/24"), Some("10.1.0.1")),
            create(Some("10.0.0.0/33"), None),
        ] {
            assert!(matches!(
                engine.create_network(invalid).await,
                Err(DockForgeError::InvalidInput(_))
            ));
        }
        let server = async {
            for auto in [true, false] {
                let (post, socket) = request(&listener).await;
                assert!(post.contains("/networks/create"));
                let body: serde_json::Value =
                    serde_json::from_str(post.split_once("\r\n\r\n").unwrap().1).unwrap();
                assert_eq!(body["Name"], "test-net");
                assert_eq!(body["Driver"], "bridge");
                assert_eq!(body["Internal"], true);
                if auto {
                    assert!(body["IPAM"]["Config"].is_null());
                } else {
                    assert_eq!(body["IPAM"]["Config"][0]["Subnet"], "10.0.0.0/24");
                    assert_eq!(body["IPAM"]["Config"][0]["Gateway"], "10.0.0.1");
                }
                respond(socket, 201, r#"{"Id":"new","Warning":""}"#).await;
            }
            for body in [
                r#"{"Id":"base","Name":"bridge"}"#,
                r#"{"Id":"taken","Name":"team","Containers":{"demo":{}}}"#,
                r#"{"Id":"new","Name":"test-net","Containers":{}}"#,
            ] {
                let (get, socket) = request(&listener).await;
                assert!(get.starts_with("GET "));
                respond(socket, 200, body).await;
            }
            let (delete, socket) = request(&listener).await;
            assert!(delete.starts_with("DELETE ") && delete.contains("/networks/new"));
            respond(socket, 204, "").await;
        };
        let client = async {
            assert_eq!(
                engine.create_network(create(None, None)).await.unwrap(),
                "new"
            );
            assert_eq!(
                engine
                    .create_network(create(Some("10.0.0.0/24"), Some("10.0.0.1")))
                    .await
                    .unwrap(),
                "new"
            );
            for id in ["base", "taken"] {
                assert!(matches!(
                    engine.remove_network(id).await,
                    Err(DockForgeError::InvalidInput(_))
                ));
            }
            engine.remove_network("new").await.unwrap();
        };
        tokio::join!(client, server);
    }

    #[tokio::test]
    async fn network_changes_sync_only_after_docker_succeeds() {
        for disconnect in [false, true] {
            check_connection(disconnect, Scenario::Success).await;
            check_connection(disconnect, Scenario::Rejected).await;
            check_connection(disconnect, Scenario::Stale).await;
        }
        check_connection(false, Scenario::AlreadyJoined).await;
        check_connection(true, Scenario::Missing).await;
        check_connection(true, Scenario::ChangedId).await;
    }

    #[tokio::test]
    async fn network_changes_roll_back_on_concurrent_file_edit() {
        check_connection(false, Scenario::Conflict).await;
        check_connection(true, Scenario::Conflict).await;
    }

    #[tokio::test]
    async fn overview_requests_all_lists_before_any_list_finishes() {
        let (engine, listener) = local_fixture().await;
        let server = async {
            let (version, socket) = request(&listener).await;
            assert!(version.contains("/version"));
            respond(socket, 200, r#"{"Version":"test","ApiVersion":"1.47"}"#).await;
            let mut requests = Vec::new();
            for _ in 0..4 {
                requests.push(request(&listener).await);
            }
            for (path, socket) in requests {
                if path.contains("/containers/json") {
                    respond(socket, 200, r#"[{"Id":"abc","Names":["/one"]}]"#).await;
                } else if path.contains("/images/json") {
                    respond(socket, 500, r#"{"message":"unavailable"}"#).await;
                } else if path.contains("/volumes") {
                    respond(socket, 200, r#"{"Volumes":[]}"#).await;
                } else {
                    assert!(path.contains("/networks"));
                    respond(socket, 200, "[]").await;
                }
            }
        };
        let (overview, ()) = tokio::join!(engine.overview(), server);
        assert!(overview.connected && overview.images.is_empty());
        assert_eq!(overview.containers[0].name, "one");
    }

    #[tokio::test]
    async fn service_logs_filter_at_source_and_keep_order_on_out_of_order_responses() {
        let (engine, listener) = local_fixture().await;
        let server = async {
            let (path, socket) = request(&listener).await;
            assert!(
                path.contains("com.docker.compose.project")
                    && path.contains("com.docker.compose.service")
            );
            let rows: Vec<_> = [("a", "web"), ("b", "web"), ("c", "db")]
                .into_iter()
                .map(|(id, service)| {
                    serde_json::json!({"Id":id, "Names":[format!("/{id}")], "Labels":{
                        "com.docker.compose.project":"demo", "com.docker.compose.service":service
                    }})
                })
                .collect();
            respond(socket, 200, &serde_json::to_string(&rows).unwrap()).await;
            let mut requests = [request(&listener).await, request(&listener).await];
            requests.sort_by(|a, b| b.0.cmp(&a.0));
            for (path, socket) in requests {
                assert!(path.contains("tail=10") && !path.contains("/c/logs"));
                respond(
                    socket,
                    200,
                    if path.contains("/b/logs") {
                        "second line\n"
                    } else {
                        "first line\n"
                    },
                )
                .await;
            }
        };
        let (logs, ()) = tokio::join!(engine.compose_service_logs("demo", Some("web"), 10), server);
        let lines: Vec<_> = logs.unwrap().into_iter().map(|l| l.line).collect();
        assert_eq!(lines, ["first line", "second line"]);
    }

    #[test]
    fn extract_health_parses_docker_status() {
        assert_eq!(
            extract_health_from_status("Up 2 hours (healthy)"),
            Some("healthy".to_string())
        );
        assert_eq!(
            extract_health_from_status("Up 5 seconds (health: starting)"),
            Some("starting".to_string())
        );
        assert_eq!(
            extract_health_from_status("Up 3 minutes (unhealthy)"),
            Some("unhealthy".to_string())
        );
        assert_eq!(extract_health_from_status("Exited (0) 2 days ago"), None);
    }

    #[tokio::test]
    #[ignore = "requires local running Docker Engine"]
    async fn local_docker_engine_overview_reads_containers() {
        let engine = DockerEngine::connect_local().expect("connect local docker");
        let overview = engine.overview().await;
        assert!(
            overview.connected,
            "expected Docker Engine connected: {:?}",
            overview.error
        );
        assert!(overview.server_version.is_some());
        assert!(!overview.containers.is_empty());
    }
}
