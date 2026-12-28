use std::{fs, io::Write, net::Ipv4Addr, path::PathBuf};

use bollard::models::{EndpointSettings, Ipam, IpamConfig, Network};
use bollard::network::{ConnectNetworkOptions, CreateNetworkOptions, DisconnectNetworkOptions};
use dockforge_core::{
    ComposeNetworkEdit, CreateNetworkRequest, DockForgeError, NetworkConnectionRequest, Result,
    TemplateLibraryManager,
};
use tempfile::NamedTempFile;

use super::DockerEngine;

pub(super) fn connectable(network: &Network) -> bool {
    !matches!(network.driver.as_deref(), Some("host" | "null"))
        && !matches!(network.name.as_deref(), Some("host" | "none"))
        && network.ingress != Some(true)
        && network.config_only != Some(true)
        && (network.scope.as_deref() != Some("swarm") || network.attachable == Some(true))
}

fn network_options(request: CreateNetworkRequest) -> Result<CreateNetworkOptions<String>> {
    let CreateNetworkRequest {
        name,
        subnet,
        gateway,
        internal,
    } = request;
    let name = name.trim();
    if !name.starts_with(|c: char| c.is_ascii_alphanumeric())
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        || matches!(name, "bridge" | "host" | "none")
    {
        return Err(DockForgeError::InvalidInput(
            "请使用有效且非内置的网络名称".into(),
        ));
    }
    let mut ipam = Ipam::default();
    if let Some(subnet) = subnet {
        let invalid =
            || DockForgeError::InvalidInput("请填写正确的 IPv4 子网，例如 172.28.0.0/16".into());
        let (address, prefix) = subnet.split_once('/').ok_or_else(invalid)?;
        let base = u32::from(address.parse::<Ipv4Addr>().map_err(|_| invalid())?);
        let prefix = prefix
            .parse::<u32>()
            .ok()
            .filter(|p| *p <= 32)
            .ok_or_else(invalid)?;
        let hosts = u32::MAX.checked_shr(prefix).unwrap_or(0);
        if base & hosts != 0 {
            return Err(invalid());
        }
        if let Some(value) = &gateway {
            let valid = value.parse::<Ipv4Addr>().is_ok_and(|ip| {
                let ip = u32::from(ip);
                ip > base && ip < (base | hosts)
            });
            if !valid {
                return Err(DockForgeError::InvalidInput(
                    "网关必须是子网内可用的 IPv4 地址".into(),
                ));
            }
        }
        ipam.config = Some(vec![IpamConfig {
            subnet: Some(subnet),
            gateway,
            ..Default::default()
        }]);
    } else if gateway.is_some() {
        return Err(DockForgeError::InvalidInput(
            "指定网关时请同时填写子网".into(),
        ));
    }
    Ok(CreateNetworkOptions {
        name: name.into(),
        check_duplicate: true,
        driver: "bridge".to_string(),
        internal,
        ipam,
        ..Default::default()
    })
}

// 文件只在项目库内解析。Docker 标签仅用于验证身份，不能作为写入路径。
fn verify_file(library: &TemplateLibraryManager, edit: &ComposeNetworkEdit) -> Result<PathBuf> {
    let path = library.resolve_stack_file(&edit.stack, &edit.file)?;
    let name = edit.file.to_ascii_lowercase();
    if !(name.ends_with(".yml") || name.ends_with(".yaml")) || !path.is_file() {
        return Err(DockForgeError::InvalidInput(
            "请选择项目库中已有的 Compose 配置".into(),
        ));
    }
    if fs::read(&path)? != edit.original.as_bytes() {
        return Err(DockForgeError::InvalidInput(
            "Compose 文件已被其他操作修改，请刷新后再试".into(),
        ));
    }
    Ok(path)
}

struct PreparedEdit {
    library: TemplateLibraryManager,
    edit: ComposeNetworkEdit,
    temp: Option<NamedTempFile>,
}

impl PreparedEdit {
    fn prepare(library: TemplateLibraryManager, edit: ComposeNetworkEdit) -> Result<Self> {
        let path = verify_file(&library, &edit)?;
        let temp = if edit.content == edit.original {
            None
        } else {
            let permissions = path.metadata()?.permissions();
            if permissions.readonly() {
                return Err(DockForgeError::InvalidInput("Compose 文件为只读".into()));
            }
            let mut temp = NamedTempFile::new_in(
                path.parent()
                    .ok_or_else(|| DockForgeError::InvalidInput("配置路径无效".into()))?,
            )?;
            temp.write_all(edit.content.as_bytes())?;
            temp.as_file().set_permissions(permissions)?;
            temp.as_file().sync_all()?;
            Some(temp)
        };
        Ok(Self {
            library,
            edit,
            temp,
        })
    }

    fn publish(self) -> Result<()> {
        let path = verify_file(&self.library, &self.edit)?;
        if let Some(temp) = self.temp {
            temp.persist(path).map_err(|e| e.error)?;
        }
        Ok(())
    }
}

impl DockerEngine {
    pub async fn create_network(&self, request: CreateNetworkRequest) -> Result<String> {
        let options = network_options(request)?;
        let network = self
            .client
            .create_network(options)
            .await
            .map_err(|e| DockForgeError::Docker(format!("创建网络失败：{e}")))?;
        Ok(network.id)
    }

    /// 返回 Docker 连接是否发生变化。仅补齐 Compose 时不改已有连接。
    pub async fn update_network_connection(
        &self,
        library: TemplateLibraryManager,
        request: NetworkConnectionRequest,
    ) -> Result<bool> {
        let NetworkConnectionRequest {
            disconnect,
            container_id,
            network_id,
            network_name,
            compose,
        } = request;
        for id in [&container_id, &network_id] {
            if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return Err(DockForgeError::InvalidInput("容器或网络 ID 无效".into()));
            }
        }
        let (container, network) = tokio::try_join!(
            self.client.inspect_container(&container_id, None),
            self.client.inspect_network::<String>(&network_id, None),
        )
        .map_err(|e| DockForgeError::Docker(format!("无法核对容器和网络，请刷新后重试：{e}")))?;
        if container.id.as_ref() != Some(&container_id)
            || network.id.as_ref() != Some(&network_id)
            || network.name.as_ref() != Some(&network_name)
        {
            return Err(DockForgeError::InvalidInput(
                "容器或网络已更换，请刷新后重试".into(),
            ));
        }
        let mode = container
            .host_config
            .as_ref()
            .and_then(|cfg| cfg.network_mode.as_deref())
            .unwrap_or_default();
        if !connectable(&network)
            || matches!(mode, "host" | "none")
            || mode.starts_with("container:")
        {
            return Err(DockForgeError::InvalidInput(
                "此网络或容器的网络模式不支持手动修改连接".into(),
            ));
        }
        let labels = container
            .config
            .and_then(|cfg| cfg.labels)
            .unwrap_or_default();
        let project = labels.get("com.docker.compose.project");
        let service = labels.get("com.docker.compose.service");
        if project != compose.as_ref().map(|edit| &edit.stack)
            || service != compose.as_ref().map(|edit| &edit.service)
        {
            return Err(DockForgeError::InvalidInput(
                "容器的 Compose 项目或服务不匹配，请刷新后重试".into(),
            ));
        }
        let endpoints = container
            .network_settings
            .and_then(|s| s.networks)
            .unwrap_or_default();
        let previous = endpoints.get(&network_name);
        if previous
            .and_then(|e| e.network_id.as_deref())
            .is_some_and(|id| !id.is_empty() && id != network_id)
            || (disconnect && previous.is_none())
        {
            return Err(DockForgeError::InvalidInput(
                "网络连接已变化，请刷新后重试".into(),
            ));
        }
        let prepared = if let Some(edit) = compose {
            Some(
                tokio::task::spawn_blocking(move || PreparedEdit::prepare(library, edit))
                    .await
                    .map_err(std::io::Error::other)??,
            )
        } else {
            None
        };
        let changed = disconnect || previous.is_none();
        let disconnect_options = || DisconnectNetworkOptions {
            container: container_id.as_str(),
            force: false,
        };
        if disconnect {
            self.client
                .disconnect_network(&network_id, disconnect_options())
                .await
                .map_err(|e| {
                    DockForgeError::Docker(format!("移除网络连接失败，未写入 Compose：{e}"))
                })?;
        } else if changed {
            let endpoint_config = EndpointSettings {
                aliases: service
                    .filter(|_| network_name != "bridge")
                    .map(|s| vec![s.clone()]),
                ..Default::default()
            };
            self.client
                .connect_network(
                    &network_id,
                    ConnectNetworkOptions {
                        container: container_id.as_str(),
                        endpoint_config,
                    },
                )
                .await
                .map_err(|e| {
                    DockForgeError::Docker(format!("加入网络失败，未写入 Compose：{e}"))
                })?;
        }
        if let Some(edit) = prepared {
            let published = tokio::task::spawn_blocking(move || edit.publish())
                .await
                .map_err(|e| DockForgeError::Io(std::io::Error::other(e)))
                .and_then(|result| result);
            if let Err(error) = published {
                if !changed {
                    return Err(error);
                }
                let rollback = if let Some(old) = previous {
                    // 只恢复用户可设置的端点参数，动态地址和端点 ID 由 Docker 重新分配。
                    self.client
                        .connect_network(
                            &network_id,
                            ConnectNetworkOptions {
                                container: container_id.as_str(),
                                endpoint_config: EndpointSettings {
                                    ipam_config: old.ipam_config.clone(),
                                    aliases: old.aliases.clone(),
                                    links: old.links.clone(),
                                    driver_opts: old.driver_opts.clone(),
                                    ..Default::default()
                                },
                            },
                        )
                        .await
                } else {
                    self.client
                        .disconnect_network(&network_id, disconnect_options())
                        .await
                };
                let message = match rollback {
                    Ok(()) if disconnect => "已重新连接原网络，动态 IP 可能变化".to_owned(),
                    Ok(()) => "已撤销本次新增的网络连接".to_owned(),
                    Err(e) => format!("无法回滚，请检查容器网络：{e}"),
                };
                return Err(DockForgeError::Docker(format!(
                    "Compose 同步失败，{message}。{error}"
                )));
            }
        }
        Ok(changed)
    }
}
