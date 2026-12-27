//! Shared integration test harness: full router backed by in-memory repos.
#![allow(dead_code)]

use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

use zakchat_server::config::Config;
use zakchat_server::realtime::{CompositeTransport, HubTransport, RealtimeTransport, WsHub};
use zakchat_server::repos::Repos;
use zakchat_server::routes::build_router;
use zakchat_server::runtime::build_execution_runtime_with;
use zakchat_server::services::mail::{build_email_sender, EmailSender};
use zakchat_server::services::reply::{ReplyEngine, StubReplyEngine, ToolRegistry};
use zakchat_server::services::sandbox::SandboxOrchestrator;
use zakchat_server::services::sandbox_docker::{
    DockerSandboxOrchestrator, FakeDockerBackend, SandboxRuntimeConfig,
};
use zakchat_server::services::vc_queue::VcQueue;
use zakchat_server::state::AppState;
use zakchat_server::storage::S3Presigner;

pub struct TestApp {
    pub state: Arc<AppState>,
    pub router: Router,
}

pub async fn test_app() -> TestApp {
    build_test_app(Config::for_tests(), Arc::new(StubReplyEngine)).await
}

pub async fn test_app_without_elite() -> TestApp {
    build_test_app(
        Config::for_tests_with_elite(false),
        Arc::new(StubReplyEngine),
    )
    .await
}

pub async fn test_app_with_engine(engine: Arc<dyn ReplyEngine>) -> TestApp {
    build_test_app(Config::for_tests(), engine).await
}

pub async fn build_test_app(config: Config, engine: Arc<dyn ReplyEngine>) -> TestApp {
    build_test_app_with(config, engine, None, None).await
}

/// Test app with an injected sandbox orchestrator (e.g. FakeDockerBackend).
pub async fn test_app_with_orchestrator(orchestrator: Arc<dyn SandboxOrchestrator>) -> TestApp {
    build_test_app_with(
        Config::for_tests(),
        Arc::new(StubReplyEngine),
        Some(orchestrator),
        None,
    )
    .await
}

/// Test app with injectable reply engine, sandbox orchestrator and VC queue.
pub async fn test_app_with_parts(
    engine: Arc<dyn ReplyEngine>,
    orchestrator: Option<Arc<dyn SandboxOrchestrator>>,
    queue: Option<Arc<dyn VcQueue>>,
) -> TestApp {
    build_test_app_with(Config::for_tests(), engine, orchestrator, queue).await
}

/// Test app with an extra realtime transport (e.g. a recording sidecar mock).
pub async fn build_test_app_with_transport(
    config: Config,
    engine: Arc<dyn ReplyEngine>,
    extra: Arc<dyn RealtimeTransport>,
) -> TestApp {
    let repos = Repos::memory();
    let runtime = build_execution_runtime_with(&config, &repos, None).expect("test runtime");
    let ws_hub = Arc::new(WsHub::new());
    let transports: Vec<Arc<dyn RealtimeTransport>> =
        vec![Arc::new(HubTransport::new(ws_hub.clone())), extra];
    let realtime: Arc<dyn RealtimeTransport> = Arc::new(CompositeTransport::new(transports));
    let storage = Arc::new(S3Presigner::from_config(&config.s3).expect("valid s3 config"));
    let email_sender = build_email_sender(&config);
    let state = Arc::new(AppState::new(
        config,
        repos,
        None,
        storage,
        realtime,
        ws_hub,
        engine,
        Arc::new(ToolRegistry::default()),
        runtime.sandbox_orchestrator,
        runtime.vc_queue,
        runtime.contact_lock,
        runtime.sandbox_jwt,
        email_sender,
    ));
    let router = build_router(state.clone());
    TestApp { state, router }
}

/// Test app whose reply engine is built by `runtime::build_execution_runtime`
/// from `config` (e.g. `SANDBOX_RUNNER=local` with a fake local agent CLI).
pub async fn test_app_with_runtime(config: Config) -> TestApp {
    let repos = Repos::memory();
    let runtime = build_execution_runtime_with(&config, &repos, None).expect("test runtime");
    let ws_hub = Arc::new(WsHub::new());
    let realtime: Arc<dyn RealtimeTransport> = Arc::new(HubTransport::new(ws_hub.clone()));
    let storage = Arc::new(S3Presigner::from_config(&config.s3).expect("valid s3 config"));
    let email_sender = build_email_sender(&config);
    let state = Arc::new(AppState::new(
        config,
        repos,
        None,
        storage,
        realtime,
        ws_hub,
        runtime.reply_engine,
        Arc::new(ToolRegistry::default()),
        runtime.sandbox_orchestrator,
        runtime.vc_queue,
        runtime.contact_lock,
        runtime.sandbox_jwt,
        email_sender,
    ));
    let router = build_router(state.clone());
    TestApp { state, router }
}

/// Test app wired with a real `DockerSandboxOrchestrator` over FakeDockerBackend
/// sharing the same in-memory repos as the HTTP handlers.
pub async fn test_app_with_fake_docker(config: Config, backend: Arc<FakeDockerBackend>) -> TestApp {
    let repos = Repos::memory();
    let orchestrator: Arc<dyn SandboxOrchestrator> = Arc::new(DockerSandboxOrchestrator::new(
        backend,
        repos.clone(),
        SandboxRuntimeConfig::from_config(&config),
    ));
    let runtime =
        build_execution_runtime_with(&config, &repos, Some(orchestrator)).expect("test runtime");
    let ws_hub = Arc::new(WsHub::new());
    let realtime: Arc<dyn RealtimeTransport> = Arc::new(HubTransport::new(ws_hub.clone()));
    let storage = Arc::new(S3Presigner::from_config(&config.s3).expect("valid s3 config"));
    let email_sender = build_email_sender(&config);
    let state = Arc::new(AppState::new(
        config,
        repos,
        None,
        storage,
        realtime,
        ws_hub,
        runtime.reply_engine,
        Arc::new(ToolRegistry::default()),
        runtime.sandbox_orchestrator,
        runtime.vc_queue,
        runtime.contact_lock,
        runtime.sandbox_jwt,
        email_sender,
    ));
    let router = build_router(state.clone());
    TestApp { state, router }
}

/// Test app with a custom email sender (e.g. recording fake or Resend client
/// pointed at a local mock HTTP server).
pub async fn build_test_app_with_email(
    config: Config,
    engine: Arc<dyn ReplyEngine>,
    email_sender: Arc<dyn EmailSender>,
) -> TestApp {
    let repos = Repos::memory();
    let runtime = build_execution_runtime_with(&config, &repos, None).expect("test runtime");
    let ws_hub = Arc::new(WsHub::new());
    let realtime: Arc<dyn RealtimeTransport> = Arc::new(HubTransport::new(ws_hub.clone()));
    let storage = Arc::new(S3Presigner::from_config(&config.s3).expect("valid s3 config"));
    let state = Arc::new(AppState::new(
        config,
        repos,
        None,
        storage,
        realtime,
        ws_hub,
        engine,
        Arc::new(ToolRegistry::default()),
        runtime.sandbox_orchestrator,
        runtime.vc_queue,
        runtime.contact_lock,
        runtime.sandbox_jwt,
        email_sender,
    ));
    let router = build_router(state.clone());
    TestApp { state, router }
}

pub async fn build_test_app_with(
    config: Config,
    engine: Arc<dyn ReplyEngine>,
    orchestrator: Option<Arc<dyn SandboxOrchestrator>>,
    queue: Option<Arc<dyn VcQueue>>,
) -> TestApp {
    let repos = Repos::memory();
    let runtime =
        build_execution_runtime_with(&config, &repos, orchestrator).expect("test runtime");
    let ws_hub = Arc::new(WsHub::new());
    let realtime: Arc<dyn RealtimeTransport> = Arc::new(HubTransport::new(ws_hub.clone()));
    let storage = Arc::new(S3Presigner::from_config(&config.s3).expect("valid s3 config"));
    let email_sender = build_email_sender(&config);
    let vc_queue = queue.unwrap_or(runtime.vc_queue);
    let state = Arc::new(AppState::new(
        config,
        repos,
        None,
        storage,
        realtime,
        ws_hub,
        engine,
        Arc::new(ToolRegistry::default()),
        runtime.sandbox_orchestrator,
        vc_queue,
        runtime.contact_lock,
        runtime.sandbox_jwt,
        email_sender,
    ));
    let router = build_router(state.clone());
    TestApp { state, router }
}

#[derive(Debug)]
pub struct TestResponse {
    pub status: StatusCode,
    pub headers: axum::http::HeaderMap,
    pub body: Value,
}

impl TestResponse {
    pub fn code(&self) -> &str {
        self.body["error"]["code"]
            .as_str()
            .unwrap_or_else(|| panic!("expected error.code in {}", self.body))
    }

    pub fn request_id(&self) -> &str {
        self.body["error"]["request_id"]
            .as_str()
            .unwrap_or_else(|| panic!("expected error.request_id in {}", self.body))
    }

    pub fn id(&self) -> &str {
        self.body["id"]
            .as_str()
            .unwrap_or_else(|| panic!("expected id in {}", self.body))
    }

    pub fn str(&self, field: &str) -> &str {
        self.body[field]
            .as_str()
            .unwrap_or_else(|| panic!("expected string {field} in {}", self.body))
    }

    pub fn arr(&self, field: &str) -> &Vec<Value> {
        self.body[field]
            .as_array()
            .unwrap_or_else(|| panic!("expected array {field} in {}", self.body))
    }
}

impl TestApp {
    pub async fn request(
        &self,
        method: Method,
        uri: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> TestResponse {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(token) = token {
            builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        let request = match body {
            Some(value) => builder
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(value.to_string()))
                .unwrap(),
            None => builder.body(Body::empty()).unwrap(),
        };
        let response = self
            .router
            .clone()
            .oneshot(request)
            .await
            .expect("router response");
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes)
                .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).to_string()))
        };
        TestResponse {
            status,
            headers,
            body,
        }
    }

    pub async fn get(&self, uri: &str, token: Option<&str>) -> TestResponse {
        self.request(Method::GET, uri, token, None).await
    }
    pub async fn post(&self, uri: &str, token: Option<&str>, body: Option<Value>) -> TestResponse {
        self.request(Method::POST, uri, token, body).await
    }
    pub async fn patch(&self, uri: &str, token: Option<&str>, body: Value) -> TestResponse {
        self.request(Method::PATCH, uri, token, Some(body)).await
    }
    pub async fn put(&self, uri: &str, token: Option<&str>, body: Value) -> TestResponse {
        self.request(Method::PUT, uri, token, Some(body)).await
    }
    pub async fn delete(&self, uri: &str, token: Option<&str>) -> TestResponse {
        self.request(Method::DELETE, uri, token, None).await
    }

    pub async fn post_raw(&self, uri: &str, token: Option<&str>, raw: &str) -> TestResponse {
        let mut builder = Request::builder()
            .method(Method::POST)
            .uri(uri)
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(token) = token {
            builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        let request = builder.body(Body::from(raw.to_string())).unwrap();
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap_or(Value::Null)
        };
        TestResponse {
            status,
            headers,
            body,
        }
    }
}

#[derive(Debug, Clone)]
pub struct TestUser {
    pub id: String,
    pub token: String,
    pub zak_id: String,
    pub refresh_token: String,
    pub device_id: String,
    pub username: String,
}

pub fn device(device_id: &str) -> Value {
    json!({ "device_id": device_id, "platform": "android", "name": "Test Device", "app_version": "1.0.0" })
}

pub async fn register_with(
    app: &TestApp,
    username: &str,
    display_name: &str,
    device_id: &str,
) -> TestResponse {
    app.post(
        "/api/v1/auth/register",
        None,
        Some(json!({
            "username": username,
            "password": "password123",
            "display_name": display_name,
            "device": device(device_id)
        })),
    )
    .await
}

pub async fn register(app: &TestApp, username: &str, display_name: &str) -> TestResponse {
    let device_id = format!("device-{username}-01");
    register_with(app, username, display_name, &device_id).await
}

pub async fn user(app: &TestApp, username: &str, display_name: &str) -> TestUser {
    let device_id = format!("device-{username}-01");
    let res = register_with(app, username, display_name, &device_id).await;
    assert_eq!(
        res.status,
        StatusCode::CREATED,
        "register failed: {}",
        res.body
    );
    TestUser {
        id: res.body["user"]["id"].as_str().unwrap().to_string(),
        token: res.str("access_token").to_string(),
        zak_id: res.body["user"]["zak_id"].as_str().unwrap().to_string(),
        refresh_token: res.str("refresh_token").to_string(),
        device_id,
        username: username.to_string(),
    }
}

pub async fn login_user(app: &TestApp, username: &str, device_id: &str) -> TestResponse {
    app.post(
        "/api/v1/auth/login",
        None,
        Some(json!({
            "identifier": username,
            "password": "password123",
            "device": device(device_id)
        })),
    )
    .await
}

pub async fn befriend(app: &TestApp, a: &TestUser, b: &TestUser) {
    let res = app
        .post(
            "/api/v1/friends/requests",
            Some(&a.token),
            Some(json!({ "user_id": b.id })),
        )
        .await;
    assert_eq!(
        res.status,
        StatusCode::CREATED,
        "friend request failed: {}",
        res.body
    );
    let request_id = res.id().to_string();
    let accepted = app
        .post(
            &format!("/api/v1/friends/requests/{request_id}/accept"),
            Some(&b.token),
            None,
        )
        .await;
    assert_eq!(
        accepted.status,
        StatusCode::OK,
        "accept failed: {}",
        accepted.body
    );
}

pub async fn create_virtual(app: &TestApp, owner: &TestUser, display_name: &str) -> String {
    let res = app
        .post(
            "/api/v1/virtual-contacts",
            Some(&owner.token),
            Some(json!({
                "display_name": display_name,
                "persona": "你是一个冷静、好奇的虚拟伙伴。",
                "bio": "virtual friend"
            })),
        )
        .await;
    assert_eq!(
        res.status,
        StatusCode::CREATED,
        "create virtual failed: {}",
        res.body
    );
    res.body["user"]["id"].as_str().unwrap().to_string()
}

/// Sends a friend request to a virtual contact (stays pending by default) and
/// has the owner approve it on the contact's behalf.
pub async fn add_virtual_friend(
    app: &TestApp,
    owner: &TestUser,
    friend: &TestUser,
    contact_id: &str,
) -> TestResponse {
    let req = app
        .post(
            "/api/v1/friends/requests",
            Some(&friend.token),
            Some(json!({ "user_id": contact_id })),
        )
        .await;
    assert_eq!(
        req.status,
        StatusCode::CREATED,
        "virtual contact request must stay pending by default: {}",
        req.body
    );
    assert_eq!(req.body["status"], "pending");
    assert_eq!(req.body["auto_accepted"], false);
    let req_id = req.id().to_string();
    let accepted = app
        .post(
            &format!("/api/v1/virtual-contacts/{contact_id}/friend-requests/{req_id}/accept"),
            Some(&owner.token),
            None,
        )
        .await;
    assert_eq!(
        accepted.status,
        StatusCode::OK,
        "owner approve failed: {}",
        accepted.body
    );
    accepted
}

pub async fn start_direct(app: &TestApp, caller: &TestUser, peer_id: &str) -> (String, StatusCode) {
    let res = app
        .post(
            "/api/v1/conversations",
            Some(&caller.token),
            Some(json!({ "type": "direct", "peer_user_id": peer_id })),
        )
        .await;
    assert!(
        res.status == StatusCode::OK || res.status == StatusCode::CREATED,
        "start direct failed: {}",
        res.body
    );
    (res.id().to_string(), res.status)
}

pub async fn send_text(app: &TestApp, token: &str, conv_id: &str, content: &str) -> TestResponse {
    app.post(
        &format!("/api/v1/conversations/{conv_id}/messages"),
        Some(token),
        Some(json!({
            "client_msg_id": uuid::Uuid::new_v4().to_string(),
            "content_type": "text",
            "content": content
        })),
    )
    .await
}

pub async fn upload_ready(
    app: &TestApp,
    token: &str,
    purpose: &str,
    filename: &str,
    mime: &str,
) -> String {
    let res = app
        .post(
            "/api/v1/media/uploads",
            Some(token),
            Some(json!({
                "purpose": purpose, "filename": filename, "mime_type": mime, "size_bytes": 1234
            })),
        )
        .await;
    assert_eq!(
        res.status,
        StatusCode::CREATED,
        "create upload failed: {}",
        res.body
    );
    let attachment_id = res.body["attachment_id"].as_str().unwrap().to_string();
    let complete = app
        .post(
            &format!("/api/v1/media/uploads/{attachment_id}/complete"),
            Some(token),
            Some(json!({})),
        )
        .await;
    assert_eq!(
        complete.status,
        StatusCode::OK,
        "complete upload failed: {}",
        complete.body
    );
    attachment_id
}

pub async fn send_friend_request(app: &TestApp, from: &TestUser, to_id: &str) -> TestResponse {
    app.post(
        "/api/v1/friends/requests",
        Some(&from.token),
        Some(json!({ "user_id": to_id })),
    )
    .await
}

pub fn assert_error(res: &TestResponse, status: StatusCode, code: &str) {
    assert_eq!(res.status, status, "unexpected status, body={}", res.body);
    assert_eq!(res.code(), code, "unexpected error code, body={}", res.body);
    assert!(res.body["error"]["request_id"].is_string());
    if let Some(header) = res.headers.get("x-request-id") {
        assert_eq!(header.to_str().unwrap(), res.request_id());
    }
}
