//! Cross-process sandbox orchestration (APP_ROLE=api -> APP_ROLE=worker).
//!
//! `docs/architecture.md` §6.3: the API process never holds
//! `/var/run/docker.sock`; sandbox mutations are forwarded to the worker's
//! internal HTTP server (`WORKER_INTERNAL_ADDR`, only on `zakchat_internal`)
//! authenticated with `X-Internal-Token`.
//!
//! Endpoints (worker):
//! - `POST /internal/sandbox/{contact_id}/start`   `{"image"}` -> `{"session_id"}`
//! - `POST /internal/sandbox/{contact_id}/stop`    `{"reason"}`
//! - `POST /internal/sandbox/{contact_id}/restart` `{"image"}` -> `{"session_id"}`
//! - `POST /internal/sandbox/{contact_id}/exec`    `{"command","timeout_ms"}` -> `SandboxExecResult`
//! - `POST /internal/sandbox/{contact_id}/remove`
//! - `GET  /internal/sandbox/healthz`              (liveness, no auth)

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::virtual_contact::SandboxStopReason;
use crate::services::sandbox::{SandboxExecResult, SandboxOrchestrator};
use crate::services::sandbox_docker::reason_name;
use crate::state::AppState;

// ---------------------------------------------------------------------------
// API-side proxy
// ---------------------------------------------------------------------------

pub struct ProxySandboxOrchestrator {
    base_url: String,
    internal_token: String,
    http: reqwest::Client,
}

impl ProxySandboxOrchestrator {
    pub fn new(base_url: impl Into<String>, internal_token: impl Into<String>) -> Self {
        let http = reqwest::Client::builder()
            // Exec can take up to 30s; leave margin for serialization.
            .timeout(Duration::from_secs(40))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            internal_token: internal_token.into(),
            http,
        }
    }

    async fn call(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
    ) -> AppResult<Value> {
        let url = format!("{}{}", self.base_url, path);
        let mut req = self
            .http
            .request(method, &url)
            .header("X-Internal-Token", &self.internal_token);
        if let Some(body) = body {
            req = req.json(&body);
        }
        let resp = req.send().await.map_err(|e| {
            AppError::sandbox_unavailable(format!("sandbox worker unavailable: {e}"))
        })?;
        let status = resp.status();
        let bytes = resp.bytes().await.map_err(|e| {
            AppError::sandbox_unavailable(format!("sandbox worker response error: {e}"))
        })?;
        let value: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        if !status.is_success() {
            let message = value
                .pointer("/error/message")
                .and_then(Value::as_str)
                .unwrap_or("sandbox worker request failed")
                .to_string();
            return Err(AppError::sandbox_unavailable(message));
        }
        Ok(value)
    }

    async fn start_or_restart(
        &self,
        action: &str,
        contact_id: Uuid,
        image: &str,
    ) -> AppResult<Uuid> {
        let value = self
            .call(
                reqwest::Method::POST,
                &format!("/internal/sandbox/{contact_id}/{action}"),
                Some(json!({"image": image})),
            )
            .await?;
        value
            .get("session_id")
            .and_then(|v| v.as_str())
            .and_then(|s| Uuid::parse_str(s).ok())
            .ok_or_else(|| {
                AppError::internal(anyhow::anyhow!("worker returned invalid session_id"))
            })
    }
}

#[async_trait]
impl SandboxOrchestrator for ProxySandboxOrchestrator {
    async fn start(&self, contact_id: Uuid, image: &str) -> AppResult<Uuid> {
        self.start_or_restart("start", contact_id, image).await
    }

    async fn stop(&self, contact_id: Uuid, reason: SandboxStopReason) -> AppResult<()> {
        self.call(
            reqwest::Method::POST,
            &format!("/internal/sandbox/{contact_id}/stop"),
            Some(json!({"reason": reason_name(reason)})),
        )
        .await
        .map(|_| ())
    }

    async fn restart(&self, contact_id: Uuid, image: &str) -> AppResult<Uuid> {
        self.start_or_restart("restart", contact_id, image).await
    }

    async fn exec(
        &self,
        contact_id: Uuid,
        command: &str,
        timeout_ms: u64,
    ) -> AppResult<SandboxExecResult> {
        let value = self
            .call(
                reqwest::Method::POST,
                &format!("/internal/sandbox/{contact_id}/exec"),
                Some(json!({"command": command, "timeout_ms": timeout_ms})),
            )
            .await?;
        serde_json::from_value(value).map_err(|e| {
            AppError::internal(anyhow::anyhow!("worker returned invalid exec result: {e}"))
        })
    }

    async fn remove(&self, contact_id: Uuid) -> AppResult<()> {
        self.call(
            reqwest::Method::POST,
            &format!("/internal/sandbox/{contact_id}/remove"),
            None,
        )
        .await
        .map(|_| ())
    }
}

// ---------------------------------------------------------------------------
// Worker-side internal HTTP server
// ---------------------------------------------------------------------------

pub fn build_worker_sandbox_router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/internal/sandbox/healthz", get(healthz))
        .route("/internal/sandbox/{contact_id}/start", post(handle_start))
        .route("/internal/sandbox/{contact_id}/stop", post(handle_stop))
        .route(
            "/internal/sandbox/{contact_id}/restart",
            post(handle_restart),
        )
        .route("/internal/sandbox/{contact_id}/exec", post(handle_exec))
        .route("/internal/sandbox/{contact_id}/remove", post(handle_remove))
        .route("/internal/sandbox/tools/exec", post(handle_tool_exec))
        .with_state(state)
}

pub async fn serve_worker_sandbox_http(
    state: Arc<AppState>,
    addr: String,
    cancel: CancellationToken,
) {
    let listener = match TcpListener::bind(&addr).await {
        Ok(listener) => listener,
        Err(err) => {
            tracing::error!(error = %err, addr = %addr, "failed to bind worker internal sandbox server");
            return;
        }
    };
    tracing::info!(addr = %addr, "worker internal sandbox HTTP listening");
    let router = build_worker_sandbox_router(state);
    let shutdown = async move {
        cancel.cancelled().await;
    };
    if let Err(err) = axum::serve(listener, router)
        .with_graceful_shutdown(shutdown)
        .await
    {
        tracing::error!(error = %err, "worker internal sandbox server exited");
    }
}

fn error_json(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({"error": {"code": code, "message": message}})),
    )
        .into_response()
}

fn require_internal_token(state: &AppState, headers: &HeaderMap) -> Result<(), Response> {
    let expected = state
        .config
        .internal_token
        .as_deref()
        .filter(|token| !token.is_empty());
    let Some(expected) = expected else {
        return Err(error_json(
            StatusCode::SERVICE_UNAVAILABLE,
            "internal_auth_not_configured",
            "INTERNAL_TOKEN is required for the worker sandbox server",
        ));
    };
    let provided = headers
        .get("x-internal-token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    if provided != expected {
        return Err(error_json(
            StatusCode::UNAUTHORIZED,
            "invalid_internal_token",
            "missing or invalid X-Internal-Token",
        ));
    }
    Ok(())
}

async fn healthz() -> Json<Value> {
    Json(json!({"status": "ok", "service": "zakchat-worker-sandbox"}))
}

#[derive(Debug, Deserialize)]
struct StartBody {
    image: String,
}

#[derive(Debug, Deserialize)]
struct StopBody {
    reason: String,
}

#[derive(Debug, Deserialize)]
struct ExecBody {
    command: String,
    timeout_ms: u64,
}

fn reason_from_name(name: &str) -> Option<SandboxStopReason> {
    match name.trim().to_ascii_lowercase().as_str() {
        "idle" => Some(SandboxStopReason::Idle),
        "manual" => Some(SandboxStopReason::Manual),
        "restart" => Some(SandboxStopReason::Restart),
        "contact_deleted" => Some(SandboxStopReason::ContactDeleted),
        "image_upgrade" => Some(SandboxStopReason::ImageUpgrade),
        "error" => Some(SandboxStopReason::Error),
        _ => None,
    }
}

async fn handle_start(
    State(state): State<Arc<AppState>>,
    Path(contact_id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<StartBody>,
) -> Response {
    if let Err(resp) = require_internal_token(&state, &headers) {
        return resp;
    }
    match state
        .sandbox_orchestrator
        .start(contact_id, &body.image)
        .await
    {
        Ok(session_id) => (StatusCode::OK, Json(json!({"session_id": session_id}))).into_response(),
        Err(err) => err.into_response(),
    }
}

async fn handle_stop(
    State(state): State<Arc<AppState>>,
    Path(contact_id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<StopBody>,
) -> Response {
    if let Err(resp) = require_internal_token(&state, &headers) {
        return resp;
    }
    let Some(reason) = reason_from_name(&body.reason) else {
        return error_json(
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_error",
            "invalid stop reason",
        );
    };
    match state.sandbox_orchestrator.stop(contact_id, reason).await {
        Ok(()) => (StatusCode::OK, Json(json!({"ok": true}))).into_response(),
        Err(err) => err.into_response(),
    }
}

async fn handle_restart(
    State(state): State<Arc<AppState>>,
    Path(contact_id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<StartBody>,
) -> Response {
    if let Err(resp) = require_internal_token(&state, &headers) {
        return resp;
    }
    match state
        .sandbox_orchestrator
        .restart(contact_id, &body.image)
        .await
    {
        Ok(session_id) => (StatusCode::OK, Json(json!({"session_id": session_id}))).into_response(),
        Err(err) => err.into_response(),
    }
}

async fn handle_exec(
    State(state): State<Arc<AppState>>,
    Path(contact_id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<ExecBody>,
) -> Response {
    if let Err(resp) = require_internal_token(&state, &headers) {
        return resp;
    }
    match state
        .sandbox_orchestrator
        .exec(contact_id, &body.command, body.timeout_ms)
        .await
    {
        Ok(result) => match serde_json::to_value(result) {
            Ok(value) => (StatusCode::OK, Json(value)).into_response(),
            Err(err) => error_json(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal_error",
                &format!("serialize exec result failed: {err}"),
            ),
        },
        Err(err) => err.into_response(),
    }
}

async fn handle_remove(
    State(state): State<Arc<AppState>>,
    Path(contact_id): Path<Uuid>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = require_internal_token(&state, &headers) {
        return resp;
    }
    match state.sandbox_orchestrator.remove(contact_id).await {
        Ok(()) => (StatusCode::OK, Json(json!({"ok": true}))).into_response(),
        Err(err) => err.into_response(),
    }
}

#[derive(Debug, Deserialize)]
struct ToolExecBody {
    contact_id: Uuid,
    run_id: Uuid,
    tool: String,
    #[serde(default)]
    args: Value,
}

async fn handle_tool_exec(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<ToolExecBody>,
) -> Response {
    if let Err(resp) = require_internal_token(&state, &headers) {
        return resp;
    }
    if !crate::services::workspace::WORKSPACE_TOOL_NAMES.contains(&body.tool.as_str()) {
        return error_json(
            StatusCode::FORBIDDEN,
            "tool_not_allowed",
            "tool is not a workspace tool",
        );
    }
    let args = if body.args.is_null() {
        json!({})
    } else {
        body.args
    };
    match crate::services::workspace::execute_tool_audited(
        &state,
        body.contact_id,
        Some(body.run_id),
        &body.tool,
        args,
        None,
    )
    .await
    {
        Ok(value) => (StatusCode::OK, Json(value)).into_response(),
        Err(err) => err.into_response(),
    }
}
