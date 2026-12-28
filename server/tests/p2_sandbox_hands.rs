//! Virtual-contact "hands": persistent workspace tools, host-side tool layer,
//! gateway tool dispatch, prompt injection, logs/audit and owner panel routes.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::extract::State;
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use axum::routing::post;
use axum::{Json, Router};
use common::*;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tower::ServiceExt;
use uuid::Uuid;

use zakchat_server::config::Config;
use zakchat_server::gateway::{build_router as build_gateway_router, GatewayConfig, GatewayState};
use zakchat_server::models::virtual_contact::VcTriggerStatus;
use zakchat_server::services::sandbox_proxy::build_worker_sandbox_router;
use zakchat_server::workers::ReplyWorker;

fn temp_root(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("zakchat-hands-{tag}-{}", Uuid::new_v4()))
}

async fn read_bytes(app: &TestApp, uri: &str, token: &str) -> (StatusCode, HeaderMap, Vec<u8>) {
    let req = Request::builder()
        .method(Method::GET)
        .uri(uri)
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap();
    let resp = app.router.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = resp
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec();
    (status, headers, bytes)
}

async fn internal_tool_call(
    router: &Router,
    token: Option<&str>,
    body: Value,
) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method(Method::POST)
        .uri("/internal/sandbox/tools/exec")
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(token) = token {
        builder = builder.header("x-internal-token", token);
    }
    let resp = router
        .clone()
        .oneshot(builder.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, json)
}

#[tokio::test]
async fn workspace_panel_list_download_delete_is_owner_only() {
    let mut config = Config::for_tests();
    config.workspace_root = temp_root("panel").to_string_lossy().to_string();
    let app = test_app_with_runtime(config.clone()).await;
    let owner = user(&app, "owner_01", "Owner").await;
    let friend = user(&app, "friend_01", "Friend").await;
    let contact_id = create_virtual(&app, &owner, "Mochi").await;
    let contact_uuid = Uuid::parse_str(&contact_id).unwrap();
    let content = "你好 hands\n";
    let tool_result = app.state.workspace.execute_tool(
        contact_uuid,
        "workspace_write",
        &json!({"path": "notes/hello.txt", "content": content}),
    );
    assert_eq!(tool_result["ok"], true, "{tool_result}");

    let base = format!("/api/v1/virtual-contacts/{contact_id}/workspace");
    // Non-owner attempts are rejected everywhere.
    assert_error(
        &app.get(&base, Some(&friend.token)).await,
        StatusCode::FORBIDDEN,
        "not_virtual_owner",
    );
    assert_error(
        &app.get(
            &format!("{base}/file?path=notes/hello.txt"),
            Some(&friend.token),
        )
        .await,
        StatusCode::FORBIDDEN,
        "not_virtual_owner",
    );
    assert_error(
        &app.delete(&format!("{base}?path=notes/hello.txt"), Some(&friend.token))
            .await,
        StatusCode::FORBIDDEN,
        "not_virtual_owner",
    );

    // Owner listing includes entries + quota usage.
    let list = app
        .get(&format!("{base}?recursive=true"), Some(&owner.token))
        .await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.body);
    let paths: Vec<&str> = list.body["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["path"].as_str().unwrap())
        .collect();
    assert!(
        paths.contains(&"notes") && paths.contains(&"notes/hello.txt"),
        "{paths:?}"
    );
    assert_eq!(list.body["usage_bytes"], content.len() as u64);
    assert!(list.body["quota_bytes"].as_u64().unwrap() >= content.len() as u64);

    // Path escape is rejected through the panel too.
    let escape = app
        .get(&format!("{base}/file?path=../secret"), Some(&owner.token))
        .await;
    assert_error(
        &escape,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );

    // Download returns raw bytes with attachment header.
    let (status, headers, bytes) = read_bytes(
        &app,
        &format!("{base}/file?path=notes/hello.txt"),
        &owner.token,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes, content.as_bytes());
    let disposition = headers
        .get(header::CONTENT_DISPOSITION)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(disposition.contains("hello.txt"), "{disposition}");

    // Soft delete moves the file to `.trash`, hidden from listing but counted.
    let del = app
        .delete(&format!("{base}?path=notes/hello.txt"), Some(&owner.token))
        .await;
    assert_eq!(del.status, StatusCode::OK, "{}", del.body);
    assert_eq!(del.body["ok"], true);
    assert_eq!(del.body["output"]["trashed"], true);
    let list = app
        .get(&format!("{base}?recursive=true"), Some(&owner.token))
        .await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.body);
    assert!(list.body["entries"]
        .as_array()
        .unwrap()
        .iter()
        .all(|e| e["path"] != "notes/hello.txt"));
    assert!(list.body["trash_bytes"].as_u64().unwrap() > 0);
    let _ = std::fs::remove_dir_all(&config.workspace_root);
}

#[tokio::test]
async fn worker_internal_tool_endpoint_enforces_token_and_workspace_rules() {
    let mut config = Config::for_tests();
    config.workspace_root = temp_root("internal").to_string_lossy().to_string();
    config.internal_token = Some("hands-internal-token".into());
    let app = test_app_with_runtime(config.clone()).await;
    let owner = user(&app, "owner_01", "Owner").await;
    let contact_id = create_virtual(&app, &owner, "Mochi").await;
    let run_id = Uuid::new_v4();
    let worker_router = build_worker_sandbox_router(app.state.clone());

    // Missing / wrong internal token -> 401.
    let (status, body) = internal_tool_call(
        &worker_router,
        None,
        json!({"contact_id": contact_id, "run_id": run_id, "tool": "workspace_list", "args": {}}),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"]["code"], "invalid_internal_token");
    let (status, _) = internal_tool_call(
        &worker_router,
        Some("wrong"),
        json!({"contact_id": contact_id, "run_id": run_id, "tool": "workspace_list", "args": {}}),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Write + read through the internal endpoint.
    let (status, body) = internal_tool_call(
        &worker_router,
        Some("hands-internal-token"),
        json!({
            "contact_id": contact_id,
            "run_id": run_id,
            "tool": "workspace_write",
            "args": {"path": "a/b.txt", "content": "hello internal"}
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["ok"], true, "{body}");
    let saved = std::path::Path::new(&config.workspace_root)
        .join(&contact_id)
        .join("a/b.txt");
    assert_eq!(std::fs::read_to_string(&saved).unwrap(), "hello internal");

    let (status, body) = internal_tool_call(
        &worker_router,
        Some("hands-internal-token"),
        json!({
            "contact_id": contact_id,
            "run_id": run_id,
            "tool": "workspace_read",
            "args": {"path": "a/b.txt"}
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["output"]["content"], "hello internal");

    // Path escape is a tool-level failure (HTTP 200, ok=false).
    let (status, body) = internal_tool_call(
        &worker_router,
        Some("hands-internal-token"),
        json!({
            "contact_id": contact_id,
            "run_id": run_id,
            "tool": "workspace_read",
            "args": {"path": "../../etc/passwd"}
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["ok"], false);
    assert_eq!(body["error"]["code"], "path_escape");

    // Non-workspace tools are not accepted by this endpoint.
    let (status, body) = internal_tool_call(
        &worker_router,
        Some("hands-internal-token"),
        json!({
            "contact_id": contact_id,
            "run_id": run_id,
            "tool": "bash",
            "args": {"command": "id"}
        }),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "tool_not_allowed");

    // Unknown contact -> 404; deleted contact -> 409.
    let (status, _) = internal_tool_call(
        &worker_router,
        Some("hands-internal-token"),
        json!({
            "contact_id": Uuid::new_v4(),
            "run_id": run_id,
            "tool": "workspace_list",
            "args": {}
        }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let deleted = app
        .delete(
            &format!("/api/v1/virtual-contacts/{contact_id}"),
            Some(&owner.token),
        )
        .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.body);
    let (status, body) = internal_tool_call(
        &worker_router,
        Some("hands-internal-token"),
        json!({
            "contact_id": contact_id,
            "run_id": run_id,
            "tool": "workspace_list",
            "args": {}
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"]["code"], "virtual_contact_deleted");
    assert!(
        !saved.exists(),
        "deleting the virtual contact removes its workspace"
    );
    let _ = std::fs::remove_dir_all(&config.workspace_root);
}

type LlmCalls = Arc<Mutex<Vec<(Option<String>, Value)>>>;

#[derive(Clone, Default)]
struct MockLlm {
    calls: LlmCalls,
    no_tools_calls: Arc<AtomicUsize>,
}

async fn mock_llm_handler(
    State(mock): State<MockLlm>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Json<Value> {
    let auth = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    mock.calls.lock().unwrap().push((auth, body.clone()));
    let messages = body
        .get("messages")
        .and_then(|m| m.as_array())
        .cloned()
        .unwrap_or_default();
    if body.get("tools").is_none() {
        mock.no_tools_calls.fetch_add(1, Ordering::SeqCst);
        return Json(json!({
            "choices": [{"message": {"role": "assistant", "content": "工具关着呢，我只能先用文字回复你。"}, "finish_reason": "stop"}],
            "usage": {"prompt_tokens": 3, "completion_tokens": 2}
        }));
    }
    let tool_rounds = messages
        .iter()
        .filter(|m| {
            m.get("role").and_then(Value::as_str) == Some("assistant")
                && m.get("tool_calls").is_some()
        })
        .count();
    if tool_rounds == 0 {
        Json(json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": "我来处理一下。",
                    "tool_calls": [
                        {"id": "c1", "type": "function", "function": {"name": "workspace_write", "arguments": json!({"path": "notes/todo.md", "content": "TODO: 写周报\n"}).to_string()}},
                        {"id": "c2", "type": "function", "function": {"name": "workspace_read", "arguments": json!({"path": "notes/todo.md"}).to_string()}}
                    ]
                },
                "finish_reason": "tool_calls"
            }],
            "usage": {"prompt_tokens": 10, "completion_tokens": 5}
        }))
    } else if tool_rounds == 1 {
        Json(json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": null,
                    "tool_calls": [
                        {"id": "c3", "type": "function", "function": {"name": "workspace_edit", "arguments": json!({"path": "notes/todo.md", "old": "TODO:", "new": "DONE:"}).to_string()}},
                        {"id": "c4", "type": "function", "function": {"name": "workspace_list", "arguments": json!({"path": "", "recursive": true}).to_string()}},
                        {"id": "c5", "type": "function", "function": {"name": "workspace_delete", "arguments": json!({"path": "notes/todo.md"}).to_string()}}
                    ]
                },
                "finish_reason": "tool_calls"
            }],
            "usage": {"prompt_tokens": 20, "completion_tokens": 6}
        }))
    } else {
        Json(json!({
            "choices": [{"message": {"role": "assistant", "content": "都办好啦，notes/todo.md 已更新并收好。"}, "finish_reason": "stop"}],
            "usage": {"prompt_tokens": 30, "completion_tokens": 8}
        }))
    }
}

async fn start_http(router: Router) -> std::net::SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    addr
}

#[tokio::test]
async fn pi_cli_agent_loop_executes_workspace_tools_end_to_end_with_persona_and_logs() {
    let mock = MockLlm::default();
    let mock_addr = start_http(
        Router::new()
            .route("/v1/chat/completions", post(mock_llm_handler))
            .with_state(mock.clone()),
    )
    .await;

    let worker_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let worker_addr = worker_listener.local_addr().unwrap();

    let mut config = Config::for_tests();
    config.workspace_root = temp_root("e2e").to_string_lossy().to_string();
    config.sandbox_runner = "local".to_string();
    config.pi_cli_format = "pi_ndjson".to_string();
    config.pi_cli_args = Vec::new();
    config.pi_cli_command =
        concat!(env!("CARGO_MANIFEST_DIR"), "/../infra/sandbox/pi_cli.py").to_string();
    config.pi_timeout_ms = 15_000;
    config.internal_token = Some("hands-e2e-internal-token".into());
    config.sandbox_jwt_secret = "hands-e2e-sandbox-secret-0123456789".into();

    let mut gw_config = GatewayConfig::for_tests();
    gw_config.sandbox_jwt_secret = config.sandbox_jwt_secret.clone();
    gw_config.internal_token = config.internal_token.clone().unwrap();
    gw_config.llm_base_url = Some(format!("http://{mock_addr}/v1"));
    gw_config.llm_api_key = Some("sk-test-provider-key".into());
    gw_config.llm_model = "mock-model".into();
    gw_config.llm_timeout_ms = 5_000;
    gw_config.llm_rpm_per_contact = 50;
    gw_config.sandbox_tool_url = Some(format!("http://{worker_addr}"));
    gw_config.sandbox_tool_timeout_ms = 10_000;
    let gateway_state = GatewayState::new(gw_config).unwrap();
    let gateway_addr = start_http(build_gateway_router(gateway_state.clone())).await;
    config.sandbox_gateway_url = format!("http://{gateway_addr}");

    let app = test_app_with_runtime(config.clone()).await;
    let worker_router = build_worker_sandbox_router(app.state.clone());
    tokio::spawn(async move {
        let _ = axum::serve(worker_listener, worker_router).await;
    });

    let owner = user(&app, "owner_01", "Owner").await;
    let contact_id = create_virtual(&app, &owner, "Mochi").await;
    let base = format!("/api/v1/virtual-contacts/{contact_id}");
    // Creator BYOK config: the worker registers it with the gateway per run, so
    // the sandbox only sees a short-lived SANDBOX_TOKEN (never the key).
    let ai_cfg = app
        .put(
            "/api/v1/me/ai-config",
            Some(&owner.token),
            json!({
                "provider": "custom",
                "base_url": format!("http://{mock_addr}/v1"),
                "model": "byok-mock",
                "api_key": "byok-secret-key"
            }),
        )
        .await;
    assert_eq!(ai_cfg.status, StatusCode::OK, "{}", ai_cfg.body);
    let memory = app
        .post(
            &format!("{base}/memories"),
            Some(&owner.token),
            Some(json!({"content": "主人喜欢茉莉花茶", "importance": 5})),
        )
        .await;
    assert_eq!(memory.status, StatusCode::CREATED, "{}", memory.body);
    let (conv_id, _) = start_direct(&app, &owner, &contact_id).await;
    let sent = send_text(
        &app,
        &owner.token,
        &conv_id,
        "帮我在工作区创建 notes/todo.md 并整理好",
    )
    .await;
    assert_eq!(sent.status, StatusCode::CREATED, "{}", sent.body);

    let worker = ReplyWorker::with_tuning(app.state.clone(), "hands-e2e", 10, 3, 60);
    assert_eq!(worker.run_once().await.unwrap(), 1);

    // Final message is the persona-voiced reply from the mock LLM.
    let history = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&owner.token),
        )
        .await;
    assert_eq!(history.status, StatusCode::OK, "{}", history.body);
    assert_eq!(history.arr("items").len(), 2, "{}", history.body);
    let ai = &history.body["items"][0];
    assert_eq!(ai["source"], "ai");
    assert_eq!(ai["sender_id"], contact_id);
    assert_eq!(ai["content"], "都办好啦，notes/todo.md 已更新并收好。");

    // Mock LLM saw the injected system prompt (persona + memory + creator/task guidance)
    // and the provider key was injected by the gateway only.
    let calls = mock.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 3, "two tool rounds + final reply");
    // BYOK key/base_url/model from the creator's config override gateway env defaults.
    assert_eq!(calls[0].0.as_deref(), Some("Bearer byok-secret-key"));
    assert_eq!(calls[0].1["model"], "byok-mock");
    let system = calls[0].1["messages"][0]["content"].as_str().unwrap();
    assert!(
        system.contains("你是一个冷静、好奇的虚拟伙伴。"),
        "{system}"
    );
    assert!(system.contains("主人喜欢茉莉花茶"), "{system}");
    assert!(system.contains("创建者"), "{system}");
    assert!(system.contains("workspace_"), "{system}");
    assert!(!system.contains("sk-test-provider-key"));
    assert!(!system.contains("byok-secret-key"));
    assert!(!system.contains("SANDBOX_TOKEN"));
    let sent_tools: Vec<&str> = calls[0].1["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["function"]["name"].as_str().unwrap())
        .collect();
    for name in [
        "workspace_list",
        "workspace_read",
        "workspace_write",
        "workspace_edit",
        "workspace_mkdir",
        "workspace_move",
        "workspace_delete",
        "workspace_search",
        "workspace_stat",
        "bash",
        "http_fetch",
        "memory_save",
    ] {
        assert!(
            sent_tools.contains(&name),
            "missing tool {name} in {sent_tools:?}"
        );
    }

    // Workspace on disk: todo.md was edited then soft-deleted into .trash.
    let contact_dir = std::path::Path::new(&config.workspace_root).join(&contact_id);
    assert!(!contact_dir.join("notes/todo.md").exists());
    let trash = contact_dir.join(".trash");
    let mut trash_files: Vec<std::path::PathBuf> = std::fs::read_dir(&trash)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    assert_eq!(trash_files.len(), 1);
    let trashed = std::fs::read_to_string(trash_files.pop().unwrap()).unwrap();
    assert!(trashed.contains("DONE: 写周报"), "{trashed}");

    // Run events include thought / tool_call / tool_result / final and no secrets.
    let runs = app.get(&format!("{base}/runs"), Some(&owner.token)).await;
    assert_eq!(runs.status, StatusCode::OK, "{}", runs.body);
    let run = &runs.arr("items")[0];
    let run_id = run["id"].as_str().unwrap();
    assert_eq!(run["status"], "succeeded", "{run}");
    assert_eq!(run["output_message_id"], ai["id"]);
    let events = app
        .get(&format!("{base}/runs/{run_id}/events"), Some(&owner.token))
        .await;
    assert_eq!(events.status, StatusCode::OK, "{}", events.body);
    let kinds: Vec<&str> = events
        .arr("items")
        .iter()
        .map(|e| e["kind"].as_str().unwrap())
        .collect();
    for expected in [
        "thought",
        "llm_request",
        "llm_response",
        "tool_call",
        "tool_result",
        "final",
    ] {
        assert!(kinds.contains(&expected), "missing {expected} in {kinds:?}");
    }
    let tool_calls: Vec<&str> = events
        .arr("items")
        .iter()
        .filter(|e| e["kind"] == "tool_call")
        .map(|e| e["payload"]["tool"].as_str().unwrap())
        .collect();
    for expected in [
        "workspace_write",
        "workspace_read",
        "workspace_edit",
        "workspace_list",
        "workspace_delete",
    ] {
        assert!(
            tool_calls.contains(&expected),
            "missing {expected} in {tool_calls:?}"
        );
    }
    let serialized = serde_json::to_string(&events.body).unwrap();
    for forbidden in [
        "sk-test-provider-key",
        "byok-secret-key",
        "hands-e2e-sandbox-secret",
        "DATABASE_URL",
    ] {
        assert!(
            !serialized.contains(forbidden),
            "run events leaked {forbidden}"
        );
    }

    // sandbox_logs(stream=pi) mirrors the thought/tool events for the panel.
    let logs = app
        .get(
            &format!("{base}/sandbox/logs?stream=pi&limit=200"),
            Some(&owner.token),
        )
        .await;
    assert_eq!(logs.status, StatusCode::OK, "{}", logs.body);
    let contents: Vec<&str> = logs
        .arr("items")
        .iter()
        .map(|l| l["content"].as_str().unwrap())
        .collect();
    assert!(
        contents
            .iter()
            .any(|c| c.contains("workspace_write") && c.contains("tool_call")),
        "{contents:?}"
    );
    assert!(
        contents
            .iter()
            .any(|c| c.contains("workspace_delete") && c.contains("tool_result")),
        "{contents:?}"
    );

    // allow_tools=false: baseline tools only, no tool events, no workspace change.
    let policy = app
        .put(
            &format!("{base}/policies/default"),
            Some(&owner.token),
            json!({"auto_reply": true, "allow_tools": false}),
        )
        .await;
    assert_eq!(policy.status, StatusCode::OK, "{}", policy.body);
    let mut before_files: Vec<String> = std::fs::read_dir(&contact_dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    before_files.sort();
    let sent2 = send_text(&app, &owner.token, &conv_id, "再帮我写个文件吧").await;
    assert_eq!(sent2.status, StatusCode::CREATED, "{}", sent2.body);
    assert_eq!(worker.run_once().await.unwrap(), 1);
    assert_eq!(mock.no_tools_calls.load(Ordering::SeqCst), 1);
    let calls2 = mock.calls.lock().unwrap().clone();
    let last = calls2.last().unwrap();
    assert!(
        last.1.get("tools").is_none(),
        "allow_tools=false must not send tools"
    );
    let system2 = last.1["messages"][0]["content"].as_str().unwrap();
    assert!(system2.contains("没有可用工具"), "{system2}");
    let history = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&owner.token),
        )
        .await;
    let ai2 = &history.body["items"][0];
    assert_eq!(ai2["content"], "工具关着呢，我只能先用文字回复你。");
    let runs = app.get(&format!("{base}/runs"), Some(&owner.token)).await;
    let run2 = &runs.arr("items")[0];
    let events2 = app
        .get(
            &format!("{base}/runs/{}/events", run2["id"].as_str().unwrap()),
            Some(&owner.token),
        )
        .await;
    assert!(events2
        .arr("items")
        .iter()
        .all(|e| e["kind"] != "tool_call" && e["kind"] != "tool_result"));
    let mut after_files: Vec<String> = std::fs::read_dir(&contact_dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    after_files.sort();
    assert_eq!(before_files, after_files);
    let _ = std::fs::remove_dir_all(&config.workspace_root);
}

#[tokio::test]
async fn agent_cli_error_event_is_retried_then_trigger_fails_without_fake_reply() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_root("retry-cli");
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("rate-limited-cli.py");
    std::fs::write(
        &script,
        r#"#!/usr/bin/env python3
import json, sys
sys.stdin.read()
print(json.dumps({"kind": "thought", "text": "trying"}))
print(json.dumps({"kind": "llm_request", "model": "fake", "message_count": 1, "tools": []}))
print(json.dumps({"kind": "error", "code": "llm_rate_limited", "message": "upstream LLM rate limited", "retryable": True}))
sys.stderr.write("upstream LLM rate limited\n")
sys.exit(1)
"#,
    )
    .unwrap();
    let mut perms = std::fs::metadata(&script).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&script, perms).unwrap();

    let mut config = Config::for_tests();
    config.sandbox_runner = "local".to_string();
    config.pi_cli_format = "pi_ndjson".to_string();
    config.pi_cli_args = Vec::new();
    config.pi_cli_command = script.to_string_lossy().to_string();
    config.pi_timeout_ms = 5_000;
    config.reply_retry_base_ms = 100;
    let app = test_app_with_runtime(config).await;
    let owner = user(&app, "owner_01", "Owner").await;
    let contact_id = create_virtual(&app, &owner, "Mochi").await;
    let (conv_id, _) = start_direct(&app, &owner, &contact_id).await;
    let sent = send_text(&app, &owner.token, &conv_id, "hi").await;
    assert_eq!(sent.status, StatusCode::CREATED, "{}", sent.body);

    let worker = ReplyWorker::with_tuning(app.state.clone(), "retry-e2e", 10, 2, 60);
    let t0 = chrono::Utc::now();
    assert_eq!(worker.run_once_at(t0).await.unwrap(), 1);
    let contact_uuid = Uuid::parse_str(&contact_id).unwrap();
    let triggers = app
        .state
        .repos
        .virtual_contacts
        .list_triggers_for_contact(contact_uuid, 10)
        .await
        .unwrap();
    assert_eq!(triggers.len(), 1);
    assert_eq!(triggers[0].attempt, 1);
    assert_eq!(triggers[0].status, VcTriggerStatus::Queued);
    assert_eq!(triggers[0].error_code.as_deref(), Some("llm_rate_limited"));

    // Second attempt exhausts max_attempts=2 -> failed, no fake reply written.
    assert_eq!(
        worker
            .run_once_at(t0 + chrono::Duration::seconds(5))
            .await
            .unwrap(),
        1
    );
    let triggers = app
        .state
        .repos
        .virtual_contacts
        .list_triggers_for_contact(contact_uuid, 10)
        .await
        .unwrap();
    assert_eq!(triggers[0].attempt, 2);
    assert_eq!(triggers[0].status, VcTriggerStatus::Failed);
    assert_eq!(triggers[0].error_code.as_deref(), Some("llm_rate_limited"));
    let history = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&owner.token),
        )
        .await;
    assert_eq!(history.arr("items").len(), 1, "no fake reply message");
    let runs = app
        .get(
            &format!("/api/v1/virtual-contacts/{contact_id}/runs"),
            Some(&owner.token),
        )
        .await;
    let items = runs.arr("items");
    assert_eq!(items.len(), 2, "one failed run per attempt");
    for run in items {
        assert_eq!(run["status"], "failed");
        assert_eq!(run["error_code"], "llm_rate_limited");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
