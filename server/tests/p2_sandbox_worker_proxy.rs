mod common;

use std::sync::Arc;

use axum::http::StatusCode;
use common::*;
use serde_json::json;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;
use zakchat_server::config::Config;
use zakchat_server::realtime::{HubTransport, RealtimeTransport, WsHub};
use zakchat_server::repos::Repos;
use zakchat_server::routes::build_router;
use zakchat_server::runtime::build_execution_runtime_with;
use zakchat_server::services::mail::build_email_sender;
use zakchat_server::services::reply::ToolRegistry;
use zakchat_server::services::sandbox::SandboxOrchestrator;
use zakchat_server::services::sandbox_docker::{
    DockerExecOutput, DockerSandboxOrchestrator, FakeDockerBackend, SandboxRuntimeConfig,
};
use zakchat_server::services::sandbox_proxy::{
    build_worker_sandbox_router, serve_worker_sandbox_http, ProxySandboxOrchestrator,
};
use zakchat_server::state::AppState;
use zakchat_server::storage::S3Presigner;

fn build_state(
    config: Config,
    repos: Repos,
    orchestrator: Arc<dyn SandboxOrchestrator>,
) -> Arc<AppState> {
    let runtime =
        build_execution_runtime_with(&config, &repos, Some(orchestrator.clone())).expect("runtime");
    let ws_hub = Arc::new(WsHub::new());
    let realtime: Arc<dyn RealtimeTransport> = Arc::new(HubTransport::new(ws_hub.clone()));
    let storage = Arc::new(S3Presigner::from_config(&config.s3).expect("s3"));
    let email_sender = build_email_sender(&config);
    Arc::new(AppState::new(
        config,
        repos,
        None,
        storage,
        realtime,
        ws_hub,
        runtime.reply_engine,
        Arc::new(ToolRegistry::default()),
        orchestrator,
        runtime.vc_queue,
        runtime.contact_lock,
        runtime.sandbox_jwt,
        email_sender,
    ))
}

#[tokio::test]
async fn api_role_forwards_sandbox_mutations_to_worker_internal_http() {
    let mut config = Config::for_tests();
    config.internal_token = Some("proxy-test-internal-token".into());
    let repos = Repos::memory();
    let backend = Arc::new(FakeDockerBackend::new());
    backend.push_exec_output(DockerExecOutput {
        exit_code: 0,
        stdout: "from worker container\n".into(),
        stderr: String::new(),
        timed_out: false,
        truncated: false,
        duration_ms: 5,
    });

    // Worker process: real DockerSandboxOrchestrator over FakeDockerBackend,
    // serving the internal sandbox HTTP endpoints on the shared repos.
    let worker_orchestrator: Arc<dyn SandboxOrchestrator> =
        Arc::new(DockerSandboxOrchestrator::new(
            backend.clone(),
            repos.clone(),
            SandboxRuntimeConfig::from_config(&config),
        ));
    let worker_state = build_state(config.clone(), repos.clone(), worker_orchestrator);
    let worker_router = build_worker_sandbox_router(worker_state.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let worker_addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, worker_router).await;
    });

    // API process: no Docker backend, ProxySandboxOrchestrator calls the worker.
    let proxy: Arc<dyn SandboxOrchestrator> = Arc::new(ProxySandboxOrchestrator::new(
        format!("http://{worker_addr}"),
        "proxy-test-internal-token",
    ));
    let api_state = build_state(config.clone(), repos.clone(), proxy.clone());
    let app = TestApp {
        router: build_router(api_state.clone()),
        state: api_state,
    };

    let owner = user(&app, "owner_01", "Owner").await;
    let friend = user(&app, "friend_01", "Friend").await;
    let contact_id = create_virtual(&app, &owner, "Mochi").await;
    add_virtual_friend(&app, &owner, &friend, &contact_id).await;
    let base = format!("/api/v1/virtual-contacts/{contact_id}");
    let container = format!("zakchat-vc-{contact_id}");

    let started = app
        .post(&format!("{base}/sandbox/start"), Some(&owner.token), None)
        .await;
    assert_eq!(started.status, StatusCode::OK, "{}", started.body);
    assert_eq!(started.body["status"], "running");
    assert_eq!(started.body["container_name"], container);
    assert_eq!(backend.specs().len(), 1);

    let exec = app
        .post(
            &format!("{base}/sandbox/exec"),
            Some(&owner.token),
            Some(json!({"command": "id", "timeout_ms": 5000})),
        )
        .await;
    assert_eq!(exec.status, StatusCode::OK, "{}", exec.body);
    assert_eq!(exec.body["exit_code"], 0);
    assert_eq!(exec.body["stdout"], "from worker container\n");
    assert_eq!(exec.body["session_id"], started.body["session_id"]);
    assert_eq!(backend.exec_calls().len(), 1);

    let restarted = app
        .post(&format!("{base}/sandbox/restart"), Some(&owner.token), None)
        .await;
    assert_eq!(restarted.status, StatusCode::OK, "{}", restarted.body);
    assert_ne!(restarted.body["session_id"], started.body["session_id"]);
    assert!(backend.specs().len() >= 2);

    let stopped = app
        .post(&format!("{base}/sandbox/stop"), Some(&owner.token), None)
        .await;
    assert_eq!(stopped.status, StatusCode::OK, "{}", stopped.body);
    assert_eq!(stopped.body["status"], "stopped");
    assert_eq!(stopped.body["stop_reason"], "manual");

    let deleted = app.delete(&base, Some(&owner.token)).await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.body);
    assert_eq!(
        backend.removed().last().map(|(n, v)| (n.as_str(), *v)),
        Some((container.as_str(), true))
    );
    assert!(backend
        .removed_volumes()
        .contains(&format!("vc-workspace-{contact_id}")));

    // Proxy maps worker orchestrator errors to sandbox_unavailable.
    let err = proxy
        .start(Uuid::new_v4(), "zakchat/sandbox-pi:dev")
        .await
        .unwrap_err();
    assert_eq!(err.code(), "sandbox_unavailable");
}

#[tokio::test]
async fn worker_internal_sandbox_http_requires_internal_token() {
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    let mut config = Config::for_tests();
    config.internal_token = Some("worker-secret-token".into());
    let repos = Repos::memory();
    let backend = Arc::new(FakeDockerBackend::new());
    let orchestrator: Arc<dyn SandboxOrchestrator> = Arc::new(DockerSandboxOrchestrator::new(
        backend,
        repos.clone(),
        SandboxRuntimeConfig::from_config(&config),
    ));
    let state = build_state(config, repos, orchestrator);
    let router = build_worker_sandbox_router(state);
    let contact = Uuid::new_v4();

    // healthz is unauthenticated liveness.
    let health = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/internal/sandbox/healthz")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(health.status(), StatusCode::OK);

    // Missing token -> 401 invalid_internal_token.
    let req = Request::builder()
        .method("POST")
        .uri(format!("/internal/sandbox/{contact}/start"))
        .header("content-type", "application/json")
        .body(axum::body::Body::from(r#"{"image":"img"}"#))
        .unwrap();
    let resp = router.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["error"]["code"], "invalid_internal_token");

    // Wrong token -> 401.
    let req = Request::builder()
        .method("POST")
        .uri(format!("/internal/sandbox/{contact}/stop"))
        .header("content-type", "application/json")
        .header("x-internal-token", "wrong")
        .body(axum::body::Body::from(r#"{"reason":"manual"}"#))
        .unwrap();
    let resp = router.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    // Invalid stop reason -> 422.
    let req = Request::builder()
        .method("POST")
        .uri(format!("/internal/sandbox/{contact}/stop"))
        .header("content-type", "application/json")
        .header("x-internal-token", "worker-secret-token")
        .body(axum::body::Body::from(r#"{"reason":"bogus"}"#))
        .unwrap();
    let resp = router.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["error"]["code"], "validation_error");
}

#[tokio::test]
async fn worker_sandbox_http_server_binds_and_serves_healthz() {
    let mut config = Config::for_tests();
    config.internal_token = Some("worker-secret-token".into());
    let repos = Repos::memory();
    let orchestrator: Arc<dyn SandboxOrchestrator> = Arc::new(DockerSandboxOrchestrator::new(
        Arc::new(FakeDockerBackend::new()),
        repos.clone(),
        SandboxRuntimeConfig::from_config(&config),
    ));
    let state = build_state(config, repos, orchestrator);
    // Reserve a free port, then start the server helper on it.
    let probe = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = probe.local_addr().unwrap();
    drop(probe);
    let cancel = CancellationToken::new();
    let handle = tokio::spawn(serve_worker_sandbox_http(
        state,
        addr.to_string(),
        cancel.clone(),
    ));
    let mut ok = false;
    for _ in 0..20 {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        if let Ok(resp) = reqwest::get(format!("http://{addr}/internal/sandbox/healthz")).await {
            if resp.status().is_success() {
                ok = true;
                break;
            }
        }
    }
    cancel.cancel();
    let _ = handle.await;
    assert!(ok, "worker sandbox HTTP healthz did not become reachable");
}
