use std::{io, net::Ipv4Addr, sync::Arc};

use axum::{
    extract::Request,
    http::{header::AUTHORIZATION, StatusCode},
    middleware::{self, Next},
    Router,
};
use dockforge_core::TemplateLibraryManager;
use rmcp::transport::{
    streamable_http_server::session::local::LocalSessionManager, StreamableHttpServerConfig,
    StreamableHttpService,
};
use serde_json::{json, Value};
use tauri::Manager;
use tokio::{net::TcpListener, task::JoinHandle};
use tokio_util::sync::CancellationToken;
use tower::ServiceExt;

use super::{approval::AiTurn, McpStatus, McpTools};

/// One desktop listener. All MCP requests share the same management lock.
pub(super) struct HttpServer {
    pub(super) status: McpStatus,
    pub(super) token: String,
    pub(super) local: LocalMcp,
    task: JoinHandle<io::Result<()>>,
}

// Use the live, authenticated router in process. No model-supplied URLs or MCP tokens cross IPC.
#[derive(Clone)]
pub(crate) struct LocalMcp {
    pub(crate) app: Option<tauri::AppHandle>,
    pub(crate) turn: Option<AiTurn>,
    router: Router,
    authorization: String,
    cancel: CancellationToken,
}

impl LocalMcp {
    pub(crate) async fn closed(&self) {
        self.cancel.cancelled().await;
    }

    pub(crate) async fn rpc(&self, method: &str, params: Value) -> Result<Value, String> {
        let body = json!({"jsonrpc":"2.0","id":1,"method":method,"params":params});
        let mut request = Request::post("/mcp")
            .header("host", "127.0.0.1")
            .header("accept", "application/json, text/event-stream")
            .header("content-type", "application/json")
            .header("mcp-protocol-version", "2025-11-25")
            .header(AUTHORIZATION, &self.authorization)
            .body(axum::body::Body::from(body.to_string()))
            .map_err(|_| "无法创建 MCP 请求")?;
        if let Some(turn) = &self.turn {
            if turn.cancelled.is_cancelled() {
                return Err("本轮授权已结束".into());
            }
            request.extensions_mut().insert(turn.clone());
        }
        let response = self.router.clone().oneshot(request).await.unwrap();
        if !response.status().is_success() {
            return Err(format!(
                "MCP 服务不可用，请检查运行状态和权限（{}）",
                response.status()
            ));
        }
        let bytes = axum::body::to_bytes(response.into_body(), 4 * 1024 * 1024)
            .await
            .map_err(|_| "MCP 响应过大或已中断")?;
        let mut message: Value = serde_json::from_slice(&bytes).map_err(|_| "无法解析 MCP 响应")?;
        if !message["result"].is_object() {
            return Err(message["error"]["message"]
                .as_str()
                .unwrap_or("MCP 请求失败")
                .to_owned());
        }
        Ok(message["result"].take())
    }
}

impl HttpServer {
    pub(super) async fn start(
        library: TemplateLibraryManager,
        mut status: McpStatus,
        token: String,
        app: Option<tauri::AppHandle>,
    ) -> io::Result<Self> {
        if token.trim().is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "缺少 MCP 访问令牌",
            ));
        }
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, status.port)).await?;
        status.port = listener.local_addr()?.port();
        let server = McpTools::new(library, status, app.clone());
        let bound_library = app.clone().map(|handle| (handle, server.library.clone()));
        let desktop = app;
        let cancel = CancellationToken::new();
        let config = StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true)
            .with_max_request_body_bytes(512 * 1024)
            .with_cancellation_token(cancel.clone())
            .enforce_origin_validation();
        let service = StreamableHttpService::new(
            move || Ok(server.clone()),
            Arc::new(LocalSessionManager::default()),
            config,
        );
        let authorization = format!("Bearer {token}");
        let expected = authorization.clone();
        let shutdown = cancel.clone();
        let auth = middleware::from_fn(move |req: Request, next: Next| {
            let library = bound_library.clone();
            let authorized = !shutdown.is_cancelled()
                && req
                    .headers()
                    .get(AUTHORIZATION)
                    .is_some_and(|h| h.as_bytes() == expected.as_bytes());
            async move {
                if !authorized {
                    return Err(StatusCode::UNAUTHORIZED);
                }
                // A changed project root invalidates both the native tools and desktop actions.
                if let Some((app, initial)) = library {
                    if app.state::<crate::AppState>().library().await.root() != initial.root() {
                        return Err(StatusCode::CONFLICT);
                    }
                }
                Ok(next.run(req).await)
            }
        });
        let app = Router::new()
            .route_service("/mcp", service)
            .route_layer(auth);
        let shutdown = cancel.clone().cancelled_owned();
        let local = LocalMcp {
            app: desktop,
            turn: None,
            router: app.clone(),
            authorization,
            cancel,
        };
        let task = tokio::spawn(async move {
            axum::serve(listener, app)
                .with_graceful_shutdown(shutdown)
                .await
        });
        Ok(Self {
            status,
            token,
            local,
            task,
        })
    }

    pub(super) fn is_running(&self) -> bool {
        !self.task.is_finished() && !self.local.cancel.is_cancelled()
    }

    pub(super) async fn stop(mut self) {
        self.local.cancel.cancel();
        if tokio::time::timeout(std::time::Duration::from_secs(2), &mut self.task)
            .await
            .is_err()
        {
            self.task.abort();
            let _ = (&mut self.task).await;
        }
    }
}

impl Drop for HttpServer {
    fn drop(&mut self) {
        self.local.cancel.cancel();
    }
}
