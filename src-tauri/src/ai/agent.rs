use serde::Serialize;
use serde_json::{json, Value};

use super::reply::ToolCall;
use crate::mcp::{desktop, LocalMcp};

#[derive(Serialize)]
#[serde(untagged)]
pub enum Delta {
    Text(String),
    Tool {
        id: String,
        name: String,
        phase: &'static str,
    },
}

pub(super) struct Tools<'a> {
    connection: &'a LocalMcp,
    pub functions: Vec<Value>,
}

impl<'a> Tools<'a> {
    pub async fn discover(connection: &'a LocalMcp) -> Result<Self, String> {
        let list = connection.rpc("tools/list", json!({})).await?;
        let functions = list["tools"]
            .as_array()
            .ok_or("无法获取 MCP 工具目录")?
            .iter()
            .map(|t| {
                let mut schema = t["inputSchema"].clone();
                if let Some(object) = schema.as_object_mut() {
                    object.remove("$schema");
                    object.remove("title");
                    object.entry("type").or_insert(json!("object"));
                    object.entry("properties").or_insert(json!({}));
                }
                json!({"type":"function","function":{
                    "name":t["name"],"description":t["description"],"parameters":schema
                }})
            })
            .collect();
        Ok(Self {
            connection,
            functions,
        })
    }

    pub async fn execute(
        &self,
        call: &ToolCall,
        send: &mut impl FnMut(Delta) -> Result<(), String>,
    ) -> Result<Value, String> {
        if !self
            .functions
            .iter()
            .any(|f| f["function"]["name"] == call.name)
        {
            return Err(format!("MCP 未授权工具 {}，请检查服务权限", call.name));
        }
        let args: Value = serde_json::from_str(if call.arguments.is_empty() {
            "{}"
        } else {
            &call.arguments
        })
        .map_err(|_| "模型给出的工具参数不是有效 JSON，操作已取消")?;
        if !args.is_object() {
            return Err("工具参数必须是对象".into());
        }
        let name = if call.name == "desktop_action" {
            args["action"].as_str().unwrap_or("desktop_action")
        } else {
            &call.name
        };
        let id = uuid::Uuid::new_v4().to_string();
        let event = |phase| Delta::Tool {
            id: id.clone(),
            name: name.to_owned(),
            phase,
        };
        send(event("running"))?;
        // Only metadata can be shared automatically. Desktop actions and resource deletion
        // have their own confirmation at the point of execution, including for external clients.
        let automatic = matches!(
            call.name.as_str(),
            "list_projects"
                | "get_project"
                | "docker_status"
                | "list_containers"
                | "list_images"
                | "list_volumes"
                | "list_networks"
                | "desktop_actions"
                | "desktop_action"
                | "remove_resource"
        );
        if !automatic {
            let app = self.connection.app.as_ref().ok_or("无法获取本机确认")?;
            if let Err(error) = desktop::request(app, &call.name, &args, false).await {
                send(event("declined"))?;
                return Err(error);
            }
        }
        let response = self
            .connection
            .rpc("tools/call", json!({"name":call.name,"arguments":args}))
            .await;
        let result = match response {
            Ok(value) => value,
            Err(error) => {
                send(event("error"))?;
                return Err(error);
            }
        };
        let data = &result["structuredContent"];
        if result["isError"] == true {
            send(event("error"))?;
            return Err(data["error"].as_str().unwrap_or("MCP 操作失败").to_string());
        }
        send(event("done"))?;
        let content = data.to_string();
        if content.len() > 128 * 1024 {
            return Err("工具已执行，但结果过长，未转发给模型。请缩小查询范围。".into());
        }
        Ok(json!({"role":"tool","tool_call_id":call.id,"content":content}))
    }
}
