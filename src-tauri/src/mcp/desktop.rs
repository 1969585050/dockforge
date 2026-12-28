use std::{
    sync::{LazyLock, Mutex},
    time::Duration,
};

use rmcp::{
    handler::server::wrapper::Parameters, model::CallToolResult, schemars, service::RequestContext,
    tool, tool_router, RoleServer,
};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::oneshot;
use uuid::Uuid;

use super::{approval::AiTurn, McpState, McpStatus, McpTools};

static ACTIONS: LazyLock<Map<String, Value>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../frontend/src/mcp/actions.json"))
        .expect("invalid desktop action catalog")
});

impl McpStatus {
    fn permits(&self, spec: &Value) -> bool {
        match spec["scope"].as_str() {
            Some("git") => self.allow_git,
            Some("workspace") => self.allow_desktop,
            Some("project") => self.allow_desktop && self.allow_projects,
            Some("docker") => self.allow_desktop && self.allow_control,
            Some("resources") => self.allow_desktop && self.allow_resources,
            Some("uninstall") => {
                self.allow_desktop
                    && self.allow_control
                    && self.allow_projects
                    && self.allow_resources
            }
            _ => false,
        }
    }
}

struct Pending {
    id: String,
    claimed: bool,
    done: oneshot::Sender<Result<Value, String>>,
}

#[derive(Default)]
pub(super) struct Gate(Mutex<Option<Pending>>);

impl Gate {
    pub(super) fn cancel(&self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take();
    }
}

struct Ticket<'a> {
    id: String,
    app: &'a AppHandle,
}

impl Drop for Ticket<'_> {
    fn drop(&mut self) {
        let state = self.app.state::<McpState>();
        let mut pending = state.pending.0.lock().unwrap_or_else(|e| e.into_inner());
        if pending.as_ref().is_some_and(|p| p.id == self.id) {
            pending.take();
        }
        let _ = self
            .app
            .emit_to("main", "dockforge://mcp-dismiss", &self.id);
    }
}

// A claim is single-use and must arrive while the original call is still alive.
#[tauri::command]
pub fn claim_mcp_request(state: State<'_, McpState>, id: String) -> Result<(), String> {
    let mut slot = state.pending.0.lock().unwrap_or_else(|e| e.into_inner());
    let pending = slot
        .as_mut()
        .filter(|p| p.id == id && !p.claimed)
        .ok_or("操作已取消或过期")?;
    pending.claimed = true;
    Ok(())
}

#[tauri::command]
pub fn finish_mcp_request(
    state: State<'_, McpState>,
    id: String,
    result: Option<Value>,
    error: Option<String>,
) -> Result<(), String> {
    let mut slot = state.pending.0.lock().unwrap_or_else(|e| e.into_inner());
    if !slot
        .as_ref()
        .is_some_and(|p| p.id == id && (p.claimed || error.is_some()))
    {
        return Err("操作已取消或过期".into());
    }
    let reply = match error {
        Some(message) => Err(message),
        None => Ok(result.unwrap_or_else(|| json!({"success": true}))),
    };
    let _ = slot.take().unwrap().done.send(reply);
    Ok(())
}

pub(crate) async fn request(
    app: &AppHandle,
    action: &str,
    params: &Value,
    execute: bool,
    turn: Option<&AiTurn>,
    image_count: usize,
) -> Result<Value, String> {
    if turn.is_some_and(|t| t.cancelled.is_cancelled()) {
        return Err("本轮授权已结束".into());
    }
    let automatic = turn.is_some_and(|t| t.automatic(action));
    if !execute && automatic {
        return Ok(Value::Null);
    }
    let state = app.state::<McpState>();
    let (done, rx) = oneshot::channel();
    let id = Uuid::new_v4().to_string();
    {
        let mut slot = state.pending.0.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_some() {
            return Err("已有操作等待本机处理".into());
        }
        *slot = Some(Pending {
            id: id.clone(),
            claimed: false,
            done,
        });
    }
    let _ticket = Ticket {
        app,
        id: id.clone(),
    };
    app.emit_to(
        "main",
        "dockforge://mcp-request",
        json!({"id":id, "action":action, "params":params, "execute":execute,
            "internal": turn.is_some(), "automatic":automatic, "imageCount":image_count}),
    )
    .map_err(|e| e.to_string())?;
    let timeout = tokio::time::timeout(Duration::from_secs(180), rx);
    let result = if let Some(turn) = turn {
        tokio::select! {
            _ = turn.cancelled.cancelled() => return Err("本轮授权已结束".into()),
            result = timeout => result,
        }
    } else {
        timeout.await
    };
    result
        .map_err(|_| "桌面请求已超时，请检查实际状态")?
        .map_err(|_| "操作已取消")?
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct Action {
    /// Exact action name from desktop_actions, e.g. git.status.
    action: String,
    /// Object matching the action's params. Omit fields marked ? when not needed.
    #[serde(default)]
    params: Map<String, Value>,
}

#[tool_router(router = desktop_tools, vis = "pub(super)")]
impl McpTools {
    /// Discover currently authorized desktop actions for Git, editor, layout, tasks, Docker and projects. Call before desktop_action.
    #[tool(annotations(read_only_hint = true))]
    async fn desktop_actions(&self, ctx: RequestContext<RoleServer>) -> CallToolResult {
        let turn = AiTurn::from_context(&ctx);
        let list: Map<_, _> = ACTIONS
            .iter()
            .filter(|(_, s)| self.options.permits(s))
            .map(|(k, v)| {
                let mut spec = v.clone();
                if turn.is_some_and(|t| t.automatic(k)) {
                    spec["confirm"] = Value::Bool(false);
                }
                (k.clone(), spec)
            })
            .collect();
        CallToolResult::structured(json!({"actions":list}))
    }

    /// Run one named operation returned by desktop_actions under the local approval policy. Never retry a declined action.
    #[tool(annotations(read_only_hint = false, destructive_hint = true))]
    async fn desktop_action(
        &self,
        Parameters(input): Parameters<Action>,
        ctx: RequestContext<RoleServer>,
    ) -> CallToolResult {
        let result: Result<Value, String> = async {
            if !ACTIONS
                .get(&input.action)
                .is_some_and(|spec| self.options.permits(spec))
            {
                return Err("操作不存在或未授权，请先调用 desktop_actions".into());
            }
            if input.action == "docker.container"
                && input.params.get("removeVolumes") == Some(&Value::Bool(true))
                && !self.options.allow_resources
            {
                return Err("删除卷还需要资源管理权限".into());
            }
            let app = self.app.as_ref().ok_or("桌面程序未连接")?;
            let _guard = self.begin_control().map_err(|e| e.to_string())?;
            request(
                app,
                &input.action,
                &Value::Object(input.params),
                true,
                AiTurn::from_context(&ctx),
                0,
            )
            .await
        }
        .await;
        match result {
            Ok(value) => CallToolResult::structured(json!({"result": value})),
            Err(error) => CallToolResult::structured_error(json!({"error":error})),
        }
    }
}
