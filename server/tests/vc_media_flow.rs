//! AI media replies: images/files from workspace or `workspace_send_file`
//! tool, persisted as normal downloadable message attachments.

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{header, Method, Request, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use axum::Router;
use common::*;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

use zakchat_server::config::Config;
use zakchat_server::models::attachment::{AttachmentPurpose, AttachmentStatus};
use zakchat_server::models::virtual_contact::VcRunEventKind;
use zakchat_server::services::reply::{
    ReplyContext, ReplyEngine, ReplyEngineError, ReplyGeneration, ReplyProgressEvent,
    StubReplyEngine, ToolRegistry,
};
use zakchat_server::services::workspace::is_executable_tool;
use zakchat_server::workers::ReplyWorker;

type MockS3Store = Arc<Mutex<HashMap<String, Vec<u8>>>>;

async fn mock_s3_handler(
    State(store): State<MockS3Store>,
    method: Method,
    uri: Uri,
    body: Bytes,
) -> Response {
    let key = uri.path().to_string();
    match method {
        Method::PUT => {
            store.lock().unwrap().insert(key, body.to_vec());
            (StatusCode::OK, "ok").into_response()
        }
        Method::GET | Method::HEAD => {
            let data = store.lock().unwrap().get(&key).cloned();
            match data {
                Some(bytes) => (
                    StatusCode::OK,
                    [(header::CONTENT_TYPE, "application/octet-stream")],
                    bytes,
                )
                    .into_response(),
                None => (StatusCode::NOT_FOUND, "missing").into_response(),
            }
        }
        _ => StatusCode::METHOD_NOT_ALLOWED.into_response(),
    }
}

async fn spawn_mock_s3() -> (String, MockS3Store) {
    let store: MockS3Store = Arc::new(Mutex::new(HashMap::new()));
    let router = Router::new()
        .fallback(any(mock_s3_handler))
        .with_state(store.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind mock s3");
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    (format!("http://{addr}"), store)
}

fn media_config(mock_s3: &str) -> Config {
    let mut config = Config::for_tests();
    config.workspace_root = std::env::temp_dir()
        .join(format!("zakchat-vc-media-{}", Uuid::new_v4()))
        .to_string_lossy()
        .to_string();
    config.s3.endpoint = mock_s3.to_string();
    config.s3.internal_endpoint = Some(mock_s3.to_string());
    config.reply_debounce_ms = 0;
    config
}

async fn raw_download(
    app: &TestApp,
    path_and_query: &str,
    token: Option<&str>,
) -> (StatusCode, Vec<u8>) {
    let mut builder = Request::builder().method("GET").uri(path_and_query);
    if let Some(token) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let resp = app
        .router
        .clone()
        .oneshot(builder.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    let bytes = resp
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec();
    (status, bytes)
}

fn path_and_query(url: &str) -> &str {
    url.strip_prefix("http://localhost:8080")
        .expect("stable media URL must use PUBLIC_BASE_URL origin")
}

async fn setup_vc_conversation(app: &TestApp, tag: &str) -> (TestUser, TestUser, String, String) {
    let owner = user(app, &format!("{tag}_owner"), "Owner").await;
    let friend = user(app, &format!("{tag}_friend"), "Friend").await;
    let contact_id = create_virtual(app, &owner, "Mochi").await;
    add_virtual_friend(app, &owner, &friend, &contact_id).await;
    let (conv_id, _) = start_direct(app, &friend, &contact_id).await;
    (owner, friend, contact_id, conv_id)
}

#[tokio::test]
async fn ai_reply_sends_workspace_image_and_file_downloadable_by_friend() {
    let (mock_s3, _store) = spawn_mock_s3().await;
    let app = test_app_with_runtime(media_config(&mock_s3)).await;
    let (owner, friend, contact_id, conv_id) = setup_vc_conversation(&app, "byok").await;
    let contact_uuid = Uuid::parse_str(&contact_id).unwrap();

    // Seed workspace files owned by the contact.
    let img_write = app.state.workspace.execute_tool(
        contact_uuid,
        "workspace_write",
        &json!({"path": "assets/cat.png", "content": "FAKE-PNG-BYTES"}),
    );
    assert_eq!(img_write["ok"], true, "{img_write}");
    let file_write = app.state.workspace.execute_tool(
        contact_uuid,
        "workspace_write",
        &json!({"path": "docs/report.txt", "content": "hello report from workspace\n"}),
    );
    assert_eq!(file_write["ok"], true, "{file_write}");

    let mock_llm = MockLlm::start(vec![
        MockLlmResponse::openai_text(
            r#"{"text":"","attachments":[{"path":"assets/cat.png","caption":"图片说明"}]}"#,
        ),
        MockLlmResponse::openai_text(
            r#"{"text":"文件也给你","attachments":[{"path":"docs/report.txt"}]}"#,
        ),
    ])
    .await;
    let cfg = configure_byok(
        &app,
        &owner.token,
        &mock_llm.base_url,
        "openai",
        "mock-model",
        "sk-media-owner-1234",
    )
    .await;
    assert_eq!(cfg.status, StatusCode::OK, "{}", cfg.body);

    // Trigger 1: image reply.
    let sent = send_text(&app, &friend.token, &conv_id, "发张图给我看看").await;
    assert_eq!(sent.status, StatusCode::CREATED, "{}", sent.body);
    let worker = ReplyWorker::with_tuning(app.state.clone(), "media-worker", 10, 1, 60);
    assert_eq!(worker.run_once().await.unwrap(), 1);

    let reqs = mock_llm.requests();
    assert_eq!(reqs.len(), 1);
    let prompt = reqs[0].all_text();
    assert!(
        prompt.contains("assets/cat.png"),
        "workspace files listed: {prompt}"
    );
    assert!(prompt.contains("docs/report.txt"));
    assert!(prompt.contains("attachments"));

    let history = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&friend.token),
        )
        .await;
    assert_eq!(history.status, StatusCode::OK, "{}", history.body);
    let latest = &history.body["items"][0];
    assert_eq!(latest["content_type"], "image", "{}", latest);
    assert_eq!(latest["source"], "ai");
    assert_eq!(latest["sender_id"], contact_id);
    assert_eq!(latest["content"], "图片说明");
    let att = &latest["attachments"][0];
    assert_eq!(att["purpose"], "chat_image");
    assert_eq!(att["filename"], "cat.png");
    assert_eq!(att["mime_type"], "image/png");
    assert!(att["url_expires_at"].is_null());
    let url = att["url"].as_str().unwrap();
    assert!(url.starts_with("http://localhost:8080/api/v1/media/"));
    let (status, bytes) = raw_download(&app, path_and_query(url), None).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "stable capability URL must download"
    );
    assert_eq!(bytes, b"FAKE-PNG-BYTES");

    // Trigger 2: file reply.
    let sent2 = send_text(&app, &friend.token, &conv_id, "再发个文件").await;
    assert_eq!(sent2.status, StatusCode::CREATED, "{}", sent2.body);
    assert_eq!(worker.run_once().await.unwrap(), 1);
    assert_eq!(mock_llm.requests().len(), 2);
    let history2 = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&friend.token),
        )
        .await;
    let latest2 = &history2.body["items"][0];
    assert_eq!(latest2["content_type"], "file", "{}", latest2);
    assert_eq!(latest2["source"], "ai");
    assert_eq!(latest2["sender_id"], contact_id);
    assert_eq!(latest2["content"], "文件也给你");
    let att2 = &latest2["attachments"][0];
    assert_eq!(att2["purpose"], "chat_file");
    assert_eq!(att2["filename"], "report.txt");
    assert_eq!(att2["mime_type"], "text/plain");
    let url2 = att2["url"].as_str().unwrap();
    let (status2, bytes2) = raw_download(&app, path_and_query(url2), Some(&friend.token)).await;
    assert_eq!(status2, StatusCode::OK);
    assert_eq!(bytes2, b"hello report from workspace\n");

    let _ = std::fs::remove_dir_all(&app.state.config.workspace_root);
}

fn tool_call_event(caption: &str) -> ReplyProgressEvent {
    ReplyProgressEvent {
        kind: VcRunEventKind::ToolCall,
        payload: json!({
            "id": "call-1",
            "tool": "workspace_send_file",
            "args": {"path": "pics/evt.png", "caption": caption}
        }),
    }
}

fn tool_event_spec(att_id: Uuid) -> ReplyProgressEvent {
    ReplyProgressEvent {
        kind: VcRunEventKind::ToolResult,
        payload: json!({
            "id": "call-1",
            "tool": "workspace_send_file",
            "ok": true,
            "output": json!({"attachment_id": att_id.to_string(), "filename": "evt.png"}).to_string(),
            "duration_ms": 5
        }),
    }
}

struct EventEngine {
    att_id: Arc<Mutex<Option<Uuid>>>,
}

#[async_trait::async_trait]
impl ReplyEngine for EventEngine {
    async fn generate_reply(
        &self,
        context: ReplyContext,
    ) -> Result<ReplyGeneration, ReplyEngineError> {
        let att_id = *self.att_id.lock().unwrap();
        if let (Some(tx), Some(att_id)) = (&context.progress, att_id) {
            let _ = tx.send(tool_call_event("工具说明")).await;
            let _ = tx.send(tool_event_spec(att_id)).await;
        }
        Ok(ReplyGeneration::Reply {
            content: String::new(),
            attachments: vec![],
        })
    }
}

#[tokio::test]
async fn workspace_send_file_tool_and_tool_events_attach_media() {
    assert!(is_executable_tool("workspace_send_file"));
    assert!(is_executable_tool("workspace_list"));
    assert!(!is_executable_tool("bash"));
    let registry = ToolRegistry::default();
    let with_tools: Vec<String> = registry
        .tools_for(true)
        .into_iter()
        .map(|t| t.name)
        .collect();
    assert!(with_tools.contains(&"workspace_send_file".to_string()));
    assert!(!registry
        .tools_for(false)
        .iter()
        .any(|t| t.name == "workspace_send_file"));
    let reply_tool = registry
        .tools_for(false)
        .into_iter()
        .find(|t| t.name == "reply")
        .expect("reply tool");
    assert!(reply_tool.parameters_schema["properties"]
        .get("attachments")
        .is_none());
    let send_tool = registry
        .tools_for(true)
        .into_iter()
        .find(|t| t.name == "workspace_send_file")
        .expect("workspace_send_file tool");
    assert!(send_tool.parameters_schema["properties"]
        .get("path")
        .is_some());

    // Part A: worker internal tool endpoint executes workspace_send_file.
    let (mock_s3, _store) = spawn_mock_s3().await;
    let mut config = media_config(&mock_s3);
    config.internal_token = Some("media-internal-token".into());
    let app = build_test_app_with(config, Arc::new(StubReplyEngine), None, None).await;
    let (owner, _friend, contact_id, _conv_id) = setup_vc_conversation(&app, "tool").await;
    let contact_uuid = Uuid::parse_str(&contact_id).unwrap();
    let write = app.state.workspace.execute_tool(
        contact_uuid,
        "workspace_write",
        &json!({"path": "pics/demo.png", "content": "TOOL-PNG-BYTES"}),
    );
    assert_eq!(write["ok"], true, "{write}");

    let worker_router =
        zakchat_server::services::sandbox_proxy::build_worker_sandbox_router(app.state.clone());
    let body = json!({
        "contact_id": contact_id,
        "run_id": Uuid::new_v4(),
        "tool": "workspace_send_file",
        "args": {"path": "pics/demo.png", "caption": "demo"}
    });
    let req = Request::builder()
        .method(Method::POST)
        .uri("/internal/sandbox/tools/exec")
        .header(header::CONTENT_TYPE, "application/json")
        .header("x-internal-token", "media-internal-token")
        .body(Body::from(body.to_string()))
        .unwrap();
    let resp = worker_router.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["ok"], true, "{json}");
    assert_eq!(json["output"]["filename"], "demo.png");
    assert_eq!(json["output"]["mime_type"], "image/png");
    assert_eq!(json["output"]["purpose"], "chat_image");
    let att_id = Uuid::parse_str(json["output"]["attachment_id"].as_str().unwrap()).unwrap();
    let att_row = app
        .state
        .repos
        .attachments
        .find(att_id)
        .await
        .unwrap()
        .expect("published attachment row");
    assert_eq!(att_row.uploader_id, contact_uuid);
    assert_eq!(att_row.status, AttachmentStatus::Ready);

    // Bad path is a clean tool error, never a panic.
    let bad_body = json!({
        "contact_id": contact_id,
        "run_id": Uuid::new_v4(),
        "tool": "workspace_send_file",
        "args": {"path": "../secret.txt"}
    });
    let bad_req = Request::builder()
        .method(Method::POST)
        .uri("/internal/sandbox/tools/exec")
        .header(header::CONTENT_TYPE, "application/json")
        .header("x-internal-token", "media-internal-token")
        .body(Body::from(bad_body.to_string()))
        .unwrap();
    let bad_resp = worker_router.oneshot(bad_req).await.unwrap();
    let bad_status = bad_resp.status();
    let bad_bytes = bad_resp.into_body().collect().await.unwrap().to_bytes();
    let bad_json: Value = serde_json::from_slice(&bad_bytes).unwrap_or(Value::Null);
    assert_eq!(bad_status, StatusCode::OK, "{bad_json}");
    assert_eq!(bad_json["ok"], false, "{bad_json}");
    let _ = owner;
    let _ = std::fs::remove_dir_all(&app.state.config.workspace_root);

    // Part B: worker scans tool_result(workspace_send_file) events and attaches.
    let (mock_s3b, _store_b) = spawn_mock_s3().await;
    let att_slot: Arc<Mutex<Option<Uuid>>> = Arc::new(Mutex::new(None));
    let engine = EventEngine {
        att_id: att_slot.clone(),
    };
    let app_b = build_test_app_with(media_config(&mock_s3b), Arc::new(engine), None, None).await;
    let (_owner_b, friend_b, contact_id_b, conv_id_b) = setup_vc_conversation(&app_b, "evt").await;
    let contact_uuid_b = Uuid::parse_str(&contact_id_b).unwrap();
    let write_b = app_b.state.workspace.execute_tool(
        contact_uuid_b,
        "workspace_write",
        &json!({"path": "pics/evt.png", "content": "EVENT-PNG-BYTES"}),
    );
    assert_eq!(write_b["ok"], true, "{write_b}");
    let att_b = zakchat_server::services::reply_media::publish_workspace_file(
        &app_b.state,
        contact_uuid_b,
        "pics/evt.png",
        None,
    )
    .await
    .unwrap();
    assert_eq!(att_b.mime_type, "image/png");
    *att_slot.lock().unwrap() = Some(att_b.id);

    let sent = send_text(&app_b, &friend_b.token, &conv_id_b, "用工具发张图").await;
    assert_eq!(sent.status, StatusCode::CREATED, "{}", sent.body);
    let worker = ReplyWorker::with_tuning(app_b.state.clone(), "evt-worker", 10, 1, 60);
    assert_eq!(worker.run_once().await.unwrap(), 1);
    let history = app_b
        .get(
            &format!("/api/v1/conversations/{conv_id_b}/messages"),
            Some(&friend_b.token),
        )
        .await;
    let latest = &history.body["items"][0];
    assert_eq!(latest["content_type"], "image", "{}", latest);
    assert_eq!(latest["source"], "ai");
    assert_eq!(latest["sender_id"], contact_id_b);
    assert_eq!(
        latest["content"], "工具说明",
        "tool caption becomes message caption when text is empty: {}",
        latest
    );
    assert_eq!(latest["attachments"][0]["id"], att_b.id.to_string());
    let url = latest["attachments"][0]["url"].as_str().unwrap();
    let (status, bytes) = raw_download(&app_b, path_and_query(url), Some(&friend_b.token)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes, b"EVENT-PNG-BYTES");

    let _ = std::fs::remove_dir_all(&app_b.state.config.workspace_root);
}

#[tokio::test]
async fn workspace_file_publish_enforces_purpose_mime_and_size_limits() {
    let (mock_s3, _store) = spawn_mock_s3().await;
    let mut config = media_config(&mock_s3);
    config.media_max_image_bytes = 16;
    let app = build_test_app_with(config, Arc::new(StubReplyEngine), None, None).await;
    let (_owner, _friend, contact_id, _conv_id) = setup_vc_conversation(&app, "cap").await;
    let contact_uuid = Uuid::parse_str(&contact_id).unwrap();
    let write = app.state.workspace.execute_tool(
        contact_uuid,
        "workspace_write",
        &json!({"path": "pics/big.png", "content": "0123456789abcdefX"}),
    );
    assert_eq!(write["ok"], true, "{write}");
    let err = zakchat_server::services::reply_media::publish_workspace_file(
        &app.state,
        contact_uuid,
        "pics/big.png",
        None,
    )
    .await
    .expect_err("image above purpose cap must be rejected");
    assert_eq!(err.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(err.code(), "payload_too_large");

    // Non-image files keep the larger file-purpose cap.
    let write_txt = app.state.workspace.execute_tool(
        contact_uuid,
        "workspace_write",
        &json!({"path": "docs/note.txt", "content": "0123456789abcdefX"}),
    );
    assert_eq!(write_txt["ok"], true, "{write_txt}");
    let att = zakchat_server::services::reply_media::publish_workspace_file(
        &app.state,
        contact_uuid,
        "docs/note.txt",
        None,
    )
    .await
    .unwrap();
    assert_eq!(att.purpose, AttachmentPurpose::ChatFile);
    assert_eq!(att.mime_type, "text/plain");
    assert_eq!(att.size_bytes, 17);
    let _ = std::fs::remove_dir_all(&app.state.config.workspace_root);
}

#[tokio::test]
async fn cleanup_unlinked_attachments_deletes_storage_objects() {
    let (mock_s3, mock) = common::spawn_mock_s3().await;
    let app = build_test_app_with(
        media_config(&mock_s3),
        Arc::new(StubReplyEngine),
        None,
        None,
    )
    .await;
    let (_owner, _friend, contact_id, _conv_id) = setup_vc_conversation(&app, "gc").await;
    let contact_uuid = Uuid::parse_str(&contact_id).unwrap();
    let write = app.state.workspace.execute_tool(
        contact_uuid,
        "workspace_write",
        &json!({"path": "pics/orphan.png", "content": "ORPHAN-PNG-BYTES"}),
    );
    assert_eq!(write["ok"], true, "{write}");
    let att = zakchat_server::services::reply_media::publish_workspace_file(
        &app.state,
        contact_uuid,
        "pics/orphan.png",
        None,
    )
    .await
    .unwrap();
    let key = format!("/{}/{}", att.bucket, att.object_key);
    assert!(
        mock.contains(&key),
        "published object must exist before cleanup: {:?}",
        mock.keys()
    );

    let cleaned = zakchat_server::services::reply_media::cleanup_unlinked_attachments(
        &app.state,
        contact_uuid,
        None,
    )
    .await;
    assert_eq!(cleaned, 1);
    assert!(
        !mock.contains(&key),
        "unlinked AI attachment object must be deleted: {:?}",
        mock.keys()
    );
    assert!(
        mock.is_empty(),
        "no orphan objects may remain: {:?}",
        mock.keys()
    );
    let row = app
        .state
        .repos
        .attachments
        .find(att.id)
        .await
        .unwrap()
        .expect("attachment row");
    assert_eq!(row.status, AttachmentStatus::Deleted);

    let again = zakchat_server::services::reply_media::cleanup_unlinked_attachments(
        &app.state,
        contact_uuid,
        None,
    )
    .await;
    assert_eq!(again, 0);
    let _ = std::fs::remove_dir_all(&app.state.config.workspace_root);
}
