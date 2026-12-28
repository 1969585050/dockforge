use std::{fs, time::Duration};

use reqwest::{Client, RequestBuilder, StatusCode};
use serde_json::{json, Value};

use super::{access_token, HttpServer, McpStatus, TemplateLibraryManager};

#[test]
fn image_grants_are_per_turn_and_cannot_grant_other_operations() {
    use super::approval::{AiTurn, ApprovalMode};
    use tokio_util::sync::CancellationToken;
    let cancel = CancellationToken::new();
    let ask = AiTurn::new(ApprovalMode::default(), cancel.clone());
    assert!(!ask.automatic("pull_image"));
    let turn = AiTurn::new(ApprovalMode::Assist, cancel.clone());
    assert!(turn.automatic("pull_image"));
    for name in [
        "remove_resource",
        "docker.removeVolume",
        "delete_project",
        "git.push",
        "container_logs",
        "project.read",
        "mcp.stop",
        "unknown",
    ] {
        assert!(!turn.automatic(name));
    }
    assert!(turn.can_offer_images());
    let in_flight = turn.clone();
    turn.allow_images(["sha256:one".to_owned()].into_iter().collect());
    assert!(in_flight.allows_image("sha256:one"));
    assert!(!turn.can_offer_images());
    assert!(!ask.allows_image("sha256:one"));
    assert!(!turn.allows_image("sha256:two"));
    assert!(!turn.automatic("remove_resource"));
    cancel.cancel();
    assert!(!turn.automatic("pull_image"));
    assert!(!turn.allows_image("sha256:one"));
    assert!(serde_json::from_str::<ApprovalMode>("\"superuser\"").is_err());
}

#[tokio::test]
async fn local_approval_does_not_change_the_service_or_external_clients() {
    use super::approval::{AiTurn, ApprovalMode};
    let root = tempfile::tempdir().unwrap();
    let server = HttpServer::start(
        TemplateLibraryManager::new(root.path()),
        McpStatus {
            port: 0,
            allow_desktop: true,
            ..Default::default()
        },
        "test".into(),
        None,
    )
    .await
    .unwrap();
    let client = TestClient::new(server.status.port);
    let mut local = server.local.clone();
    let params = json!({"name":"desktop_actions","arguments":{}});
    for mode in [ApprovalMode::Assist, ApprovalMode::Full, ApprovalMode::Ask] {
        local.turn = Some(AiTurn::new(mode, Default::default()));
        let data = local.rpc("tools/call", params.clone()).await.unwrap();
        let actions = &data["structuredContent"]["actions"];
        assert_eq!(actions["layout.set"]["confirm"], mode == ApprovalMode::Ask);
        assert_eq!(
            actions["app.configure"]["confirm"],
            mode != ApprovalMode::Full
        );
        assert!(actions["git.push"].is_null());
        assert!(actions["docker.removeVolume"].is_null());
        let external = client
            .call(
                "test",
                "desktop_actions",
                json!({"approval":"full","internal":true}),
            )
            .await;
        let outside = &external["result"]["structuredContent"]["actions"];
        assert_eq!(outside["layout.set"]["confirm"], true);
        assert_eq!(outside["app.configure"]["confirm"], true);
    }
    local.turn.as_ref().unwrap().cancelled.cancel();
    assert!(local.rpc("tools/call", params).await.is_err());
    server.stop().await;
}

#[test]
fn mode_credentials_are_stable_and_independent() {
    let store = dockforge_sync::InMemorySecretStore::default();
    let mut tokens = std::collections::HashSet::new();
    for bits in 0..32 {
        let options = McpStatus {
            port: 0,
            allow_control: bits & 1 != 0,
            allow_projects: bits & 2 != 0,
            allow_resources: bits & 4 != 0,
            allow_git: bits & 8 != 0,
            allow_desktop: bits & 16 != 0,
        };
        let token = access_token(&store, options).unwrap();
        assert_eq!(token, access_token(&store, options).unwrap());
        assert!(tokens.insert(token));
    }
}

struct TestClient {
    http: Client,
    url: String,
}

#[tokio::test]
async fn built_in_router_shares_permissions_and_expires_on_shutdown() {
    let dir = tempfile::tempdir().unwrap();
    let server = HttpServer::start(
        TemplateLibraryManager::new(dir.path()),
        McpStatus {
            allow_resources: true,
            ..Default::default()
        },
        "internal-only".into(),
        None,
    )
    .await
    .unwrap();
    let local = server.local.clone();
    let list = local.rpc("tools/list", json!({})).await.unwrap();
    let tools = list["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 10);
    assert!(tools.iter().any(|tool| tool["name"] == "pull_image"));
    assert!(!tools.iter().any(|tool| tool["name"] == "create_project"));
    for (name, arguments) in [
        ("pull_image", json!({"image":"--all-tags"})),
        ("pull_image", json!({"image":"nginx;echo"})),
        (
            "remove_resource",
            json!({"kind":"volume","target":"db","confirm_target":"other"}),
        ),
    ] {
        let result = local
            .rpc("tools/call", json!({"name":name,"arguments":arguments}))
            .await
            .unwrap();
        assert_eq!(result["isError"], true);
    }
    server.stop().await;
    assert!(local.rpc("tools/list", json!({})).await.is_err());
}

impl TestClient {
    fn new(port: u16) -> Self {
        Self {
            http: Client::builder()
                .no_proxy()
                .timeout(Duration::from_secs(5))
                .build()
                .unwrap(),
            url: format!("http://127.0.0.1:{port}/mcp"),
        }
    }

    fn request(&self, method: &str, params: Value) -> RequestBuilder {
        self.http
            .post(&self.url)
            .header("accept", "application/json, text/event-stream")
            .header("mcp-protocol-version", "2025-11-25")
            .json(&json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}))
    }

    async fn rpc(&self, token: &str, method: &str, params: Value) -> Value {
        self.request(method, params)
            .bearer_auth(token)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap()
    }

    async fn call(&self, token: &str, tool: &str, args: Value) -> Value {
        self.rpc(token, "tools/call", json!({"name":tool,"arguments":args}))
            .await
    }

    async fn project(&self, tool: &str, args: Value) -> Value {
        let out = self.call("projects", tool, args).await;
        assert!(
            out["error"].is_null() && out["result"]["isError"] != true,
            "{out}"
        );
        out["result"]["structuredContent"].clone()
    }

    async fn reject(&self, tool: &str, args: Value) {
        let out = self.call("projects", tool, args).await;
        assert!(
            out["result"]["isError"] == true || out["error"].is_object(),
            "{out}"
        );
    }
}

#[tokio::test]
async fn project_crud_preserves_unrelated_projects_and_rejects_stale_updates() {
    let root = tempfile::tempdir().unwrap();
    let options = McpStatus {
        allow_projects: true,
        ..Default::default()
    };
    let server = HttpServer::start(
        TemplateLibraryManager::new(root.path()),
        options,
        "projects".into(),
        None,
    )
    .await
    .unwrap();
    let client = TestClient::new(server.status.port);
    let tools = client.rpc("projects", "tools/list", json!({})).await;
    let tools = tools["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 13);
    assert!(!tools
        .iter()
        .any(|t| t["name"] == "compose_action" || t["name"] == "container_action"));
    let demo = json!({"project":"demo","kind":"hybrid","compose_content":"services: {}\n"});
    let created = client.project("create_project", demo.clone()).await;
    assert_eq!(created["summary"]["kind"], "hybrid");
    assert!(root.path().join("demo/Dockerfile").is_file());
    client.reject("create_project", demo).await;
    let file = json!({"project":"demo","file":"compose.yaml"});
    let initial = client.project("read_project_file", file.clone()).await;
    assert_eq!(initial["content"], "services: {}\n");
    let mut edit = file.clone();
    edit["content"] = json!("services:\n  api:\n    image: alpine\n");
    client.reject("write_project_file", edit.clone()).await;
    edit["revision"] = initial["revision"].clone();
    let saved = client.project("write_project_file", edit.clone()).await;
    assert_ne!(saved["revision"], initial["revision"]);
    client.reject("write_project_file", edit.clone()).await;
    let updated = client.project("read_project_file", file).await;
    assert_eq!(updated["content"], edit["content"]);
    client
        .project(
            "write_project_file",
            json!({"project":"demo","file":"README.md","content":"sample"}),
        )
        .await;
    client
        .project("create_project", json!({"project":"other"}))
        .await;
    client
        .reject(
            "rename_project",
            json!({"project":"demo","new_name":"other"}),
        )
        .await;
    client
        .project(
            "rename_project",
            json!({"project":"demo","new_name":"renamed"}),
        )
        .await;
    assert!(!root.path().join("demo").exists());
    client
        .reject(
            "delete_project",
            json!({"project":"renamed","confirm_project":"other"}),
        )
        .await;
    assert_eq!(
        fs::read_to_string(root.path().join("renamed/README.md")).unwrap(),
        "sample"
    );
    client
        .project(
            "delete_project",
            json!({"project":"renamed","confirm_project":"renamed"}),
        )
        .await;
    assert!(!root.path().join("renamed").exists());
    assert!(root.path().join("other/compose.yaml").is_file());
    server.stop().await;
}

#[tokio::test]
async fn project_files_stay_in_the_library_and_secrets_are_off_limits() {
    let root = tempfile::tempdir().unwrap();
    let options = McpStatus {
        allow_projects: true,
        allow_control: true,
        ..Default::default()
    };
    let server = HttpServer::start(
        TemplateLibraryManager::new(root.path()),
        options,
        "projects".into(),
        None,
    )
    .await
    .unwrap();
    let client = TestClient::new(server.status.port);
    let list = client.rpc("projects", "tools/list", json!({})).await;
    assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 15);
    client
        .project(
            "create_project",
            json!({"project":"demo","kind":"dockerfile","dockerfile_content":"FROM scratch\n"}),
        )
        .await;
    fs::write(root.path().join("demo/.env"), "SECRET=hidden").unwrap();
    for file in [
        ".env",
        ".ENV.prod",
        "private.pem",
        "../Dockerfile",
        "..\\compose.yml",
        "compose.yaml:stream",
        ".git/config",
    ] {
        client
            .reject("read_project_file", json!({"project":"demo","file":file}))
            .await;
        client
            .reject(
                "write_project_file",
                json!({"project":"demo","file":file,"content":"bad"}),
            )
            .await;
    }
    client
        .reject("create_project", json!({"project":"../demo"}))
        .await;
    client
        .reject(
            "rename_project",
            json!({"project":"demo","new_name":"../escape"}),
        )
        .await;
    client
        .reject(
            "delete_project",
            json!({"project":"..","confirm_project":".."}),
        )
        .await;
    assert_eq!(
        fs::read_to_string(root.path().join("demo/.env")).unwrap(),
        "SECRET=hidden"
    );
    server.stop().await;
}

#[tokio::test]
async fn listener_checks_credentials_origin_and_releases_the_port() {
    let root = tempfile::tempdir().unwrap();
    let library = || TemplateLibraryManager::new(root.path());
    let server = HttpServer::start(library(), McpStatus::default(), "reader".into(), None)
        .await
        .unwrap();
    let port = server.status.port;
    assert!(server.is_running());
    assert!(
        HttpServer::start(library(), server.status, "reader".into(), None)
            .await
            .is_err()
    );
    let client = TestClient::new(port);
    let tools = || client.request("tools/list", json!({}));
    assert_eq!(
        tools().send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    let cross_origin = tools()
        .bearer_auth("reader")
        .header("origin", "https://example.com")
        .send()
        .await
        .unwrap();
    assert_eq!(cross_origin.status(), StatusCode::FORBIDDEN);
    let init = client
        .rpc(
            "reader",
            "initialize",
            json!({
                "protocolVersion":"2025-11-25", "capabilities":{},
                "clientInfo":{"name":"desktop-test","version":"1"}
            }),
        )
        .await;
    assert_eq!(init["result"]["serverInfo"]["name"], "dockforge");
    server.stop().await;
    let options = McpStatus {
        port,
        allow_control: true,
        allow_projects: false,
        ..Default::default()
    };
    let server = HttpServer::start(library(), options, "manager".into(), None)
        .await
        .unwrap();
    assert_eq!(
        tools().bearer_auth("reader").send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    let list = client.rpc("manager", "tools/list", json!({})).await;
    let tools = list["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 10);
    assert!(!tools.iter().any(|t| t["name"] == "delete_project"));
    for name in ["container_action", "compose_action"] {
        let tool = tools.iter().find(|tool| tool["name"] == name).unwrap();
        assert_eq!(tool["annotations"]["destructiveHint"], true);
    }
    for (name, args) in [
        (
            "container_action",
            json!({"container":"demo","action":"remove"}),
        ),
        (
            "container_action",
            json!({"container":"../other","action":"start"}),
        ),
        ("container_logs", json!({"container":"demo","tail":201})),
        (
            "compose_action",
            json!({"project":"../other","action":"up"}),
        ),
    ] {
        let out = client.call("manager", name, args).await;
        assert!(
            out["result"]["isError"] == true || out["error"].is_object(),
            "{out}"
        );
    }
    server.stop().await;
}

#[tokio::test]
async fn read_only_tools_protect_project_contents_and_reject_control() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("demo");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("compose.yaml"), "services: {}").unwrap();
    fs::write(dir.join(".env"), "TOKEN=must_stay_private").unwrap();
    let server = HttpServer::start(
        TemplateLibraryManager::new(root.path()),
        McpStatus::default(),
        "reader".into(),
        None,
    )
    .await
    .unwrap();
    let client = TestClient::new(server.status.port);
    let list = client.rpc("reader", "tools/list", json!({})).await;
    let tools = list["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 8);
    assert!(tools
        .iter()
        .all(|tool| tool["annotations"]["readOnlyHint"] == true));
    let projects = client.call("reader", "list_projects", json!({})).await;
    assert_eq!(
        projects["result"]["structuredContent"]["projects"][0]["name"],
        "demo"
    );
    let detail = client
        .call("reader", "get_project", json!({"project":"demo"}))
        .await;
    assert_eq!(
        detail["result"]["structuredContent"]["summary"]["hasEnv"],
        true
    );
    assert!(!detail.to_string().contains("must_stay_private"));
    let out = client
        .call("reader", "get_project", json!({"project":"../elsewhere"}))
        .await;
    assert_eq!(out["result"]["isError"], true);
    for tool in [
        "container_action",
        "compose_action",
        "create_project",
        "read_project_file",
        "write_project_file",
        "rename_project",
        "delete_project",
    ] {
        let denied = client.call("reader", tool, json!({})).await;
        assert!(
            denied["error"]["message"].as_str().is_some_and(
                |message| message.contains(tool) || message.to_lowercase().contains("tool")
            ),
            "{denied}"
        );
    }
    server.stop().await;
}

#[tokio::test]
async fn desktop_catalog_only_exposes_authorized_operations() {
    let root = tempfile::tempdir().unwrap();
    for (git, desktop, projects, docker, resources) in [
        (true, false, false, false, false),
        (false, true, false, true, false),
        (true, true, true, true, true),
    ] {
        let options = McpStatus {
            allow_git: git,
            allow_desktop: desktop,
            allow_projects: projects,
            allow_control: docker,
            allow_resources: resources,
            port: 0,
        };
        let server = HttpServer::start(
            TemplateLibraryManager::new(root.path()),
            options,
            "catalog".into(),
            None,
        )
        .await
        .unwrap();
        let client = TestClient::new(server.status.port);
        if git && desktop && projects && docker && resources {
            let list = server.local.rpc("tools/list", json!({})).await.unwrap();
            assert_eq!(list["tools"].as_array().unwrap().len(), 19);
        }
        let output = client.call("catalog", "desktop_actions", json!({})).await;
        let actions = output["result"]["structuredContent"]["actions"]
            .as_object()
            .unwrap();
        assert_eq!(actions.contains_key("git.push"), git);
        assert_eq!(actions.contains_key("editor.action"), desktop && projects);
        assert_eq!(
            actions.contains_key("docker.removeVolume"),
            desktop && resources
        );
        assert_eq!(actions.contains_key("docker.build"), desktop && docker);
        assert_eq!(actions.contains_key("ui.panel"), desktop);
        assert_eq!(
            actions.contains_key("docker.uninstall"),
            desktop && projects && docker && resources
        );
        for action in ["mcp_access_token", "ai_key_status", "arbitrary"] {
            let denied = client
                .call("catalog", "desktop_action", json!({"action":action}))
                .await;
            assert_eq!(denied["result"]["isError"], true);
        }
        server.stop().await;
    }
}
