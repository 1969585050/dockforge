use super::*;
use axum::{
    http::{header::AUTHORIZATION, HeaderMap},
    routing::post,
    Router,
};
use dockforge_sync::InMemorySecretStore;
use serde_json::Value;

#[test]
fn endpoints_are_normalized_and_keys_stay_with_their_endpoint() {
    let base = endpoint("https://example.org/v1/").unwrap();
    assert_eq!(
        base,
        endpoint("https://example.org/v1/chat/completions").unwrap()
    );
    assert_eq!(
        endpoint("https://api.deepseek.com").unwrap().as_str(),
        DEEPSEEK
    );
    assert!(endpoint("http://127.0.0.1:11434/v1").is_ok());
    for bad in [
        "http://remote.test",
        "https://user:pw@host",
        "file:///tmp",
        "https://host/?key=secret",
    ] {
        assert!(endpoint(bad).is_err());
    }
    let store = InMemorySecretStore::default();
    store.set_secret(SERVICE, &account(&base), "test").unwrap();
    assert_eq!(
        credential(&base, &store).unwrap().1.as_deref(),
        Some("test")
    );
    for other in [
        "https://example.org/v2",
        "https://api.deepseek.com.example.org",
        "https://example.net/v1",
    ] {
        assert_eq!(
            credential(&endpoint(other).unwrap(), &store).unwrap(),
            ("none", None)
        );
    }
}

#[tokio::test]
async fn sends_history_and_streams_only_visible_content() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = endpoint(&format!("http://{}/v1", listener.local_addr().unwrap())).unwrap();
    let app =
        Router::new().route(
            "/v1/chat/completions",
            post(|headers: HeaderMap, data: String| async move {
                let body: Value = serde_json::from_str(&data).unwrap();
                assert_eq!(headers[AUTHORIZATION], "Bearer test-key");
                assert_eq!(body["model"], "test-model");
                assert_eq!(body["stream"], true);
                assert_eq!(body["messages"][0]["role"], "system");
                assert_eq!(body["messages"][1]["content"], "你好");
                (
                    [("content-type", "text/event-stream")],
                    concat!(": heartbeat\r\n\r\n",
                "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"hidden\"}}]}\r\n\r\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"你\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"好\"}}]}\n\n",
                "data: [DONE]\n\n"),
                )
            }),
        );
    let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let mut parts = Vec::new();
    complete(
        url,
        Some("test-key".into()),
        "test-model",
        vec![Message {
            role: Role::User,
            content: "你好".into(),
        }],
        None,
        |s| {
            if let Delta::Text(text) = s {
                parts.push(text);
            }
            Ok(())
        },
    )
    .await
    .unwrap();
    task.abort();
    assert_eq!(parts, ["你", "好"]);
}

#[tokio::test]
async fn accepts_json_fallback_and_rejects_incomplete_streams() {
    let mut text = String::new();
    let response = axum::http::Response::builder()
        .header("content-type", "application/json; charset=utf-8")
        .body(r#"{"choices":[{"message":{"content":"ok"}}]}"#)
        .unwrap();
    reply::read(response.into(), |s| {
        text += &s;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(text, "ok");
    let empty = axum::http::Response::new("data: [DONE]\n\n");
    assert!(reply::read(empty.into(), |_| Ok(())).await.is_err());
    let broken =
        axum::http::Response::new("data: {\"choices\":[{\"delta\":{\"content\":\"part\"}}]}\n\n");
    assert!(reply::read(broken.into(), |_| Ok(())).await.is_err());
}

#[tokio::test]
async fn model_calls_live_mcp_and_receives_result_without_credentials() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("fixture")).unwrap();
    std::fs::write(root.path().join("fixture/compose.yaml"), "services: {}\n").unwrap();
    let (_server, local) = crate::mcp::test_connection(root.path()).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = endpoint(&format!("http://{}/v1", listener.local_addr().unwrap())).unwrap();
    let app = Router::new().route(
        "/v1/chat/completions",
        post(|data: String| async move {
            assert!(!data.contains("test-internal-token"));
            let body: Value = serde_json::from_str(&data).unwrap();
            let tools = body["tools"].as_array().unwrap();
            assert!(tools
                .iter()
                .any(|t| t["function"]["name"] == "list_projects"));
            assert!(!tools
                .iter()
                .any(|t| t["function"]["name"] == "container_action"));
            let history = body["messages"].as_array().unwrap();
            let last = history.last().unwrap();
            let packets = if last["role"] == "user" {
                vec![
                    json!({"tool_calls":[{"index":0,"id":"call_01","type":"function",
                "function":{"name":"list_projects","arguments":"{"}}]}),
                    json!({"tool_calls":[{"index":0,"function":{"arguments":"}"}}]}),
                ]
            } else {
                assert_eq!(last["role"], "tool");
                assert_eq!(last["tool_call_id"], "call_01");
                assert!(last["content"].as_str().unwrap().contains("fixture"));
                assert_eq!(history[2]["tool_calls"][0]["function"]["arguments"], "{}");
                vec![json!({"content":"已查到 fixture"})]
            };
            let mut sse = String::new();
            for delta in packets {
                sse.push_str(&format!(
                    "data: {}\n\n",
                    json!({"choices":[{"delta":delta}]})
                ));
            }
            sse.push_str("data: [DONE]\n\n");
            ([("content-type", "text/event-stream")], sse)
        }),
    );
    let handle = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let mut events = Vec::new();
    complete(
        url,
        None,
        "mock",
        vec![Message {
            role: Role::User,
            content: "查看项目".into(),
        }],
        Some(&local),
        |part| {
            events.push(json!(part));
            Ok(())
        },
    )
    .await
    .unwrap();
    handle.abort();
    assert_eq!(events[0]["phase"], "running");
    assert_eq!(events[1]["phase"], "done");
    assert_eq!(events[2], "已查到 fixture");
    let tools = Tools::discover(&local).await.unwrap();
    for name in ["create_project", "container_action", "unexpected"] {
        let call = reply::ToolCall {
            name: name.to_owned(),
            id: "attempt".to_owned(),
            arguments: r#"{"project":"never"}"#.into(),
        };
        assert!(tools.execute(&call, &mut |_| Ok(())).await.is_err());
    }
    assert!(!root.path().join("never").exists());
}
