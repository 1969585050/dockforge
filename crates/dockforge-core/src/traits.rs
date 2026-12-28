use serde::{Deserialize, Serialize};

use crate::error::Result;

/// 预留多主机扩展配置（第一版仅使用 Local）。
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum DockerHostConfig {
    #[default]
    Local,
    Tcp {
        url: String,
    },
    Ssh {
        host: String,
        user: Option<String>,
        port: Option<u16>,
    },
}

/// 系统凭据库抽象，便于生产使用 keyring、测试使用内存实现。
pub trait SecretStore: Send + Sync {
    fn set_secret(&self, service: &str, account: &str, value: &str) -> Result<()>;
    fn get_secret(&self, service: &str, account: &str) -> Result<Option<String>>;
    fn delete_secret(&self, service: &str, account: &str) -> Result<()>;
}
