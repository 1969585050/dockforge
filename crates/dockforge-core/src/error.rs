use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DockForgeError {
    #[error("无效参数: {0}")]
    InvalidInput(String),

    #[error("未找到资源: {0}")]
    NotFound(String),

    #[error("资源已存在: {0}")]
    AlreadyExists(String),

    #[error("安全校验失败: {0}")]
    SecurityViolation(String),

    #[error("文件 IO 错误: {0}")]
    Io(#[from] std::io::Error),

    #[error("序列化错误: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Docker 错误: {0}")]
    Docker(String),

    #[error("命令执行失败 ({exit_code:?}): {message}")]
    CommandFailed {
        exit_code: Option<i32>,
        message: String,
    },

    #[error("Git 同步错误: {0}")]
    Sync(String),

    #[error("同步存在冲突: {0}")]
    SyncConflict(String),

    #[error("凭据存储错误: {0}")]
    SecretStore(String),
}

pub type Result<T> = std::result::Result<T, DockForgeError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorResponse {
    pub code: String,
    pub message: String,
}

impl From<&DockForgeError> for ErrorResponse {
    fn from(err: &DockForgeError) -> Self {
        let code = match err {
            DockForgeError::InvalidInput(_) => "INVALID_INPUT",
            DockForgeError::NotFound(_) => "NOT_FOUND",
            DockForgeError::AlreadyExists(_) => "ALREADY_EXISTS",
            DockForgeError::SecurityViolation(_) => "SECURITY_VIOLATION",
            DockForgeError::Io(_) => "IO_ERROR",
            DockForgeError::Json(_) => "JSON_ERROR",
            DockForgeError::Docker(_) => "DOCKER_ERROR",
            DockForgeError::CommandFailed { .. } => "COMMAND_FAILED",
            DockForgeError::Sync(_) => "SYNC_ERROR",
            DockForgeError::SyncConflict(_) => "SYNC_CONFLICT",
            DockForgeError::SecretStore(_) => "SECRET_STORE_ERROR",
        };
        Self {
            code: code.to_string(),
            message: err.to_string(),
        }
    }
}

impl From<DockForgeError> for String {
    fn from(err: DockForgeError) -> Self {
        err.to_string()
    }
}
