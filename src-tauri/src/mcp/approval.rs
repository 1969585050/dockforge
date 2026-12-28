use std::{
    collections::HashSet,
    sync::{Arc, Mutex, OnceLock},
};

use dockforge_core::NetworkInfo;
use rmcp::{service::RequestContext, RoleServer};
use serde::Deserialize;
use tokio_util::sync::CancellationToken;

#[derive(Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ApprovalMode {
    #[default]
    Ask,
    Assist,
    Full,
}

// 只由内置对话在进程内传递，外部 HTTP 请求、模型参数和 MCP 令牌都不能设置。
#[derive(Clone)]
pub(crate) struct AiTurn {
    mode: ApprovalMode,
    pub(crate) cancelled: CancellationToken,
    images: Arc<OnceLock<HashSet<String>>>,
    pub(super) listed_networks: Arc<Mutex<Vec<NetworkInfo>>>,
}

impl AiTurn {
    pub(crate) fn new(mode: ApprovalMode, cancelled: CancellationToken) -> Self {
        Self {
            mode,
            cancelled,
            images: Arc::default(),
            listed_networks: Arc::default(),
        }
    }

    pub(super) fn from_context(ctx: &RequestContext<RoleServer>) -> Option<&Self> {
        ctx.extensions
            .get::<axum::http::request::Parts>()?
            .extensions
            .get()
    }

    pub(crate) fn automatic(&self, action: &str) -> bool {
        if self.cancelled.is_cancelled() {
            return false;
        }
        match self.mode {
            ApprovalMode::Ask => false,
            ApprovalMode::Assist => matches!(
                action,
                "pull_image"
                    | "layout.set"
                    | "layout.reset"
                    | "ui.project"
                    | "ui.service"
                    | "ui.panel"
                    | "project.entries"
                    | "project.createEntry"
            ),
            ApprovalMode::Full => true,
        }
    }

    pub(super) fn allow_images(&self, snapshot: HashSet<String>) {
        let _ = self.images.set(snapshot);
    }

    pub(super) fn can_offer_images(&self) -> bool {
        self.mode != ApprovalMode::Full
            && self.images.get().is_none()
            && !self.cancelled.is_cancelled()
    }

    pub(crate) fn allows_image(&self, id: &str) -> bool {
        !self.cancelled.is_cancelled() && self.images.get().is_some_and(|ids| ids.contains(id))
    }
}
