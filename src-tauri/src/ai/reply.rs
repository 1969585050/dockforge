use reqwest::{header::CONTENT_TYPE, Response};
use serde_json::{json, Value};

const BAD_REPLY: &str = "无法解析回复，请确认接口支持 Chat Completions";
const INTERRUPTED: &str = "回复中断，请重试";

#[derive(Default, Debug)]
pub(super) struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

#[derive(Default, Debug)]
pub(super) struct Assistant {
    pub content: String,
    pub calls: Vec<ToolCall>,
}

impl Assistant {
    pub fn message(&self) -> Value {
        let calls: Vec<_> = self.calls.iter().map(|c| json!({
            "type":"function", "id": c.id, "function":{"name":c.name,"arguments":c.arguments}
        })).collect();
        json!({"role":"assistant","content":self.content,"tool_calls":calls})
    }
}

fn parse(
    data: &[u8],
    reply: &mut Assistant,
    send: &mut impl FnMut(String) -> Result<(), String>,
) -> Result<bool, String> {
    let value: Value = serde_json::from_slice(data).map_err(|_| BAD_REPLY)?;
    if !value["error"].is_null() {
        return Err("AI 服务返回错误，请检查接口和模型配置".into());
    }
    let choice = &value["choices"][0];
    let part = choice.get("delta").unwrap_or(&choice["message"]);
    if let Some(text) = part["content"].as_str().filter(|text| !text.is_empty()) {
        reply.content.push_str(text);
        send(text.to_owned())?;
    }
    if let Some(calls) = part["tool_calls"].as_array() {
        for (position, delta) in calls.iter().enumerate() {
            let index = delta["index"].as_u64().unwrap_or(position as u64);
            if index >= 8 {
                return Err("单次工具调用数量过多，请缩小任务范围".into());
            }
            let index = index as usize;
            if reply.calls.len() <= index {
                reply.calls.resize_with(index + 1, ToolCall::default);
            }
            let call = &mut reply.calls[index];
            call.id.push_str(delta["id"].as_str().unwrap_or_default());
            call.name
                .push_str(delta["function"]["name"].as_str().unwrap_or_default());
            if let Some(args) = delta["function"].get("arguments") {
                if let Some(s) = args.as_str() {
                    call.arguments.push_str(s);
                } else if args.is_object() {
                    call.arguments.push_str(&args.to_string());
                }
            }
        }
    }
    if !reply.calls.is_empty() && choice["finish_reason"] == "length" {
        return Err("工具调用参数不完整，未执行操作".into());
    }
    Ok(choice["finish_reason"].is_string() || choice["message"].is_object())
}

pub(super) async fn read(
    mut response: Response,
    mut send: impl FnMut(String) -> Result<(), String>,
) -> Result<Assistant, String> {
    let json = response
        .headers()
        .get(CONTENT_TYPE)
        .is_some_and(|t| t.as_bytes().starts_with(b"application/json"));
    let mut buffer = Vec::new();
    let mut size = 0;
    let mut reply = Assistant::default();
    let mut finished = false;
    while let Some(chunk) = response.chunk().await.map_err(|_| INTERRUPTED)? {
        size += chunk.len();
        if size > 8 * 1024 * 1024 {
            return Err("回复过长，请缩小问题范围".into());
        }
        buffer.extend_from_slice(&chunk);
        if json {
            continue;
        }
        // Keep incomplete UTF-8 characters and SSE lines until the next HTTP chunk.
        let mut consumed = 0;
        for line in buffer.split_inclusive(|&byte| byte == b'\n') {
            if !line.ends_with(b"\n") {
                break;
            }
            consumed += line.len();
            let Some(data) = line.strip_prefix(b"data:") else {
                continue;
            };
            let data = data.trim_ascii();
            if data == b"[DONE]" {
                finished = true;
                break;
            }
            if !data.is_empty() {
                finished = parse(data, &mut reply, &mut send)?;
            }
            if finished {
                break;
            }
        }
        buffer.drain(..consumed);
        if finished {
            break;
        }
    }
    if json {
        finished = parse(&buffer, &mut reply, &mut send)?;
    }
    if !finished {
        return Err(INTERRUPTED.into());
    }
    if reply
        .calls
        .iter()
        .any(|call| call.id.is_empty() || call.name.is_empty())
    {
        return Err("模型返回的工具调用缺少名称或 ID，未执行操作".into());
    }
    if reply.content.is_empty() && reply.calls.is_empty() {
        return Err("没有收到文本回复，请检查模型配置或换个问题".into());
    }
    Ok(reply)
}
