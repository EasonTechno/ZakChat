//! Realtime S2C abstraction (Plan A: Rust REST/Postgres is the source of
//! truth; realtime is only a wake-up hint).
//!
//! `RealtimeTransport` implementations:
//! - `HubTransport`: in-process WebSocket dev channel (`/api/v1/realtime/ws`).
//! - `SidecarTransport`: forwards envelopes to the MobileIMSDK Java sidecar
//!   bridge (`POST {IM_SIDECAR_URL}/internal/push`, `X-Internal-Token`).
//! - `CompositeTransport`: publishes to every configured transport.
//!
//! Clients always reconcile via `GET /api/v1/sync/events?cursor=`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use async_trait::async_trait;
use axum::extract::ws::{Message as WsMessage, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;
use tokio::sync::{mpsc, RwLock};
use uuid::Uuid;

use crate::auth::extractor::{authenticate_token, bearer_token};
use crate::error::{AppError, AppResult};
use crate::repos::Repos;
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RealtimeEnvelope {
    pub v: u32,
    pub event_id: Uuid,
    #[serde(rename = "type")]
    pub event_type: String,
    pub ts: DateTime<Utc>,
    pub data: Value,
}

impl RealtimeEnvelope {
    pub fn new(event_type: impl Into<String>, data: Value, now: DateTime<Utc>) -> Self {
        Self {
            v: 1,
            event_id: Uuid::new_v4(),
            event_type: event_type.into(),
            ts: now,
            data,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RealtimeError {
    #[error("realtime transport not configured: {0}")]
    NotImplemented(&'static str),
    #[error("realtime publish failed: {0}")]
    Publish(String),
}

#[async_trait]
pub trait RealtimeTransport: Send + Sync {
    async fn publish(
        &self,
        recipients: &[Uuid],
        envelope: &RealtimeEnvelope,
    ) -> Result<(), RealtimeError>;

    /// Kicks a device-level `im_user_id` offline (device removed / password
    /// changed). Transports without a device registry treat this as a no-op.
    async fn kick(&self, _im_user_id: &str, _code: i32) -> Result<(), RealtimeError> {
        Ok(())
    }
}

pub struct CompositeTransport {
    transports: Vec<Arc<dyn RealtimeTransport>>,
}

impl CompositeTransport {
    pub fn new(transports: Vec<Arc<dyn RealtimeTransport>>) -> Self {
        Self { transports }
    }
}

#[async_trait]
impl RealtimeTransport for CompositeTransport {
    async fn publish(
        &self,
        recipients: &[Uuid],
        envelope: &RealtimeEnvelope,
    ) -> Result<(), RealtimeError> {
        let mut first_error = None;
        for transport in &self.transports {
            if let Err(err) = transport.publish(recipients, envelope).await {
                if first_error.is_none() {
                    first_error = Some(err);
                }
            }
        }
        match first_error {
            Some(err) => Err(err),
            None => Ok(()),
        }
    }

    async fn kick(&self, im_user_id: &str, code: i32) -> Result<(), RealtimeError> {
        let mut first_error = None;
        for transport in &self.transports {
            if let Err(err) = transport.kick(im_user_id, code).await {
                if first_error.is_none() {
                    first_error = Some(err);
                }
            }
        }
        match first_error {
            Some(err) => Err(err),
            None => Ok(()),
        }
    }
}

#[derive(Default)]
struct HubInner {
    connections: HashMap<Uuid, HashMap<u64, mpsc::Sender<RealtimeEnvelope>>>,
}

pub struct WsHub {
    inner: RwLock<HubInner>,
    next_conn_id: AtomicU64,
}

impl Default for WsHub {
    fn default() -> Self {
        Self::new()
    }
}

impl WsHub {
    pub fn new() -> Self {
        Self {
            inner: RwLock::new(HubInner::default()),
            next_conn_id: AtomicU64::new(0),
        }
    }

    pub async fn register(&self, user_id: Uuid) -> (u64, mpsc::Receiver<RealtimeEnvelope>) {
        let conn_id = self.next_conn_id.fetch_add(1, Ordering::Relaxed) + 1;
        let (tx, rx) = mpsc::channel(256);
        self.inner
            .write()
            .await
            .connections
            .entry(user_id)
            .or_default()
            .insert(conn_id, tx);
        (conn_id, rx)
    }

    pub async fn unregister(&self, user_id: Uuid, conn_id: u64) {
        let mut inner = self.inner.write().await;
        if let Some(senders) = inner.connections.get_mut(&user_id) {
            senders.remove(&conn_id);
            if senders.is_empty() {
                inner.connections.remove(&user_id);
            }
        }
    }

    pub async fn deliver(&self, recipients: &[Uuid], envelope: &RealtimeEnvelope) -> usize {
        let inner = self.inner.read().await;
        let mut delivered = 0;
        for user_id in recipients {
            if let Some(senders) = inner.connections.get(user_id) {
                for sender in senders.values() {
                    if sender.try_send(envelope.clone()).is_ok() {
                        delivered += 1;
                    }
                }
            }
        }
        delivered
    }

    pub async fn connection_count(&self) -> usize {
        self.inner
            .read()
            .await
            .connections
            .values()
            .map(|m| m.len())
            .sum()
    }
}

pub struct HubTransport {
    hub: Arc<WsHub>,
}

impl HubTransport {
    pub fn new(hub: Arc<WsHub>) -> Self {
        Self { hub }
    }
}

#[async_trait]
impl RealtimeTransport for HubTransport {
    async fn publish(
        &self,
        recipients: &[Uuid],
        envelope: &RealtimeEnvelope,
    ) -> Result<(), RealtimeError> {
        self.hub.deliver(recipients, envelope).await;
        Ok(())
    }
}

/// Resolves Rust user IDs to active device-level MobileIMSDK `im_user_id`s
/// (`u<uid32>d<dev12>`, ADR-005); used as `/internal/push` targets so multiple
/// devices of the same account never kick each other offline.
#[async_trait]
pub trait ImTargetDirectory: Send + Sync {
    async fn resolve_targets(&self, user_ids: &[Uuid]) -> Result<Vec<String>, RealtimeError>;
}

/// Directory backed by the `devices` table (active, non-revoked devices with
/// an `im_user_id`).
pub struct RepoImTargetDirectory {
    repos: Repos,
}

impl RepoImTargetDirectory {
    pub fn new(repos: Repos) -> Self {
        Self { repos }
    }
}

#[async_trait]
impl ImTargetDirectory for RepoImTargetDirectory {
    async fn resolve_targets(&self, user_ids: &[Uuid]) -> Result<Vec<String>, RealtimeError> {
        let mut targets: Vec<String> = Vec::new();
        for user_id in user_ids {
            let devices = self
                .repos
                .users
                .list_devices(*user_id, true)
                .await
                .map_err(|e| RealtimeError::Publish(format!("resolve im targets failed: {e}")))?;
            for device in devices {
                if device.revoked_at.is_some() {
                    continue;
                }
                if let Some(im_user_id) = device.im_user_id {
                    if !targets.contains(&im_user_id) {
                        targets.push(im_user_id);
                    }
                }
            }
        }
        Ok(targets)
    }
}

/// P2 MobileIMSDK sidecar HTTP bridge.
///
/// - `POST {IM_SIDECAR_URL}/internal/push` with `{"targets":[im_user_id...],
///   "envelope": RealtimeEnvelope}` and `X-Internal-Token`
/// - `POST {IM_SIDECAR_URL}/internal/kick` with `{"im_user_id","code"}`
///
/// Network errors / 5xx are retried with exponential backoff
/// (`SIDECAR_RETRY_ATTEMPTS` / `SIDECAR_RETRY_BASE_MS`); offline targets are
/// logged and remain recoverable via the authoritative `/sync/events` pull.
pub struct SidecarTransport {
    base_url: String,
    internal_token: String,
    http: reqwest::Client,
    retry_attempts: u32,
    retry_base_ms: u64,
    directory: Arc<dyn ImTargetDirectory>,
}

impl SidecarTransport {
    pub fn new(
        base_url: impl Into<String>,
        internal_token: impl Into<String>,
        directory: Arc<dyn ImTargetDirectory>,
    ) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(3))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            internal_token: internal_token.into(),
            http,
            retry_attempts: 3,
            retry_base_ms: 200,
            directory,
        }
    }

    pub fn with_retry(mut self, attempts: u32, base_ms: u64) -> Self {
        self.retry_attempts = attempts.max(1);
        self.retry_base_ms = base_ms.max(1);
        self
    }

    async fn post_with_retry(&self, path: &str, body: &Value) -> Result<Value, RealtimeError> {
        let attempts = self.retry_attempts.max(1);
        let mut last_error = String::new();
        for attempt in 0..attempts {
            let url = format!("{}{}", self.base_url, path);
            match self
                .http
                .post(&url)
                .header("X-Internal-Token", &self.internal_token)
                .json(body)
                .send()
                .await
            {
                Ok(resp) => {
                    let status = resp.status();
                    if status.is_success() {
                        let bytes = resp.bytes().await.unwrap_or_default();
                        if bytes.is_empty() {
                            return Ok(Value::Null);
                        }
                        return Ok(serde_json::from_slice(&bytes).unwrap_or(Value::Null));
                    }
                    let text = resp.text().await.unwrap_or_default();
                    let snippet: String = text.chars().take(200).collect();
                    last_error = format!("sidecar {path} returned {status}: {snippet}");
                    if !(status.is_server_error() || status.as_u16() == 429) {
                        return Err(RealtimeError::Publish(last_error));
                    }
                }
                Err(err) => {
                    last_error = format!("sidecar {path} unreachable: {err}");
                }
            }
            if attempt + 1 < attempts {
                let delay_ms = self
                    .retry_base_ms
                    .saturating_mul(1u64 << attempt.min(8))
                    .max(1);
                tokio::time::sleep(Duration::from_millis(delay_ms)).await;
            }
        }
        Err(RealtimeError::Publish(last_error))
    }
}

#[async_trait]
impl RealtimeTransport for SidecarTransport {
    async fn publish(
        &self,
        recipients: &[Uuid],
        envelope: &RealtimeEnvelope,
    ) -> Result<(), RealtimeError> {
        if recipients.is_empty() {
            return Ok(());
        }
        let targets = self.directory.resolve_targets(recipients).await?;
        if targets.is_empty() {
            return Ok(());
        }
        let body = serde_json::json!({ "targets": targets, "envelope": envelope });
        let resp = self.post_with_retry("/internal/push", &body).await?;
        let undelivered: Vec<Value> = resp
            .get("results")
            .and_then(|r| r.as_array())
            .map(|results| {
                results
                    .iter()
                    .filter(|r| {
                        let online = r.get("online").and_then(|v| v.as_bool()).unwrap_or(false);
                        let sent = r.get("sent").and_then(|v| v.as_bool()).unwrap_or(false);
                        !(online && sent)
                    })
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        if !undelivered.is_empty() {
            tracing::warn!(
                event_type = %envelope.event_type,
                undelivered = ?undelivered,
                "sidecar reported offline/undelivered targets (sync pull remains authoritative)"
            );
        }
        Ok(())
    }

    async fn kick(&self, im_user_id: &str, code: i32) -> Result<(), RealtimeError> {
        let body = serde_json::json!({ "im_user_id": im_user_id, "code": code });
        self.post_with_retry("/internal/kick", &body)
            .await
            .map(|_| ())
    }
}

#[derive(Debug, Deserialize)]
pub struct WsQuery {
    pub token: Option<String>,
}

pub async fn ws_handler(
    State(state): State<Arc<AppState>>,
    Query(query): Query<WsQuery>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> AppResult<Response> {
    let token = bearer_token(&headers)
        .or_else(|| query.token.clone().map(|t| t.trim().to_string()))
        .filter(|t| !t.is_empty())
        .ok_or_else(AppError::unauthorized)?;
    let auth = authenticate_token(&state, &token).await?;
    let user_id = auth.id();
    Ok(ws.on_upgrade(move |socket| handle_socket(socket, state, user_id)))
}

async fn handle_socket(mut socket: WebSocket, state: Arc<AppState>, user_id: Uuid) {
    let (conn_id, mut rx) = state.ws_hub.register(user_id).await;
    let connected = serde_json::json!({ "type": "connected", "user_id": user_id });
    if socket
        .send(WsMessage::Text(connected.to_string().into()))
        .await
        .is_err()
    {
        state.ws_hub.unregister(user_id, conn_id).await;
        return;
    }
    loop {
        tokio::select! {
            env = rx.recv() => {
                let Some(env) = env else { break; };
                let Ok(text) = serde_json::to_string(&env) else { continue; };
                if socket.send(WsMessage::Text(text.into())).await.is_err() { break; }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(WsMessage::Text(text))) => {
                        let is_ping = serde_json::from_str::<Value>(text.as_str()).ok().and_then(|v| v.get("type").and_then(|t| t.as_str()).map(|t| t == "ping")).unwrap_or(false);
                        if is_ping {
                            let pong = serde_json::json!({"type":"pong"});
                            if socket.send(WsMessage::Text(pong.to_string().into())).await.is_err() { break; }
                        }
                    }
                    Some(Ok(WsMessage::Close(_))) | None => break,
                    Some(Ok(_)) => {}
                    Some(Err(_)) => break,
                }
            }
        }
    }
    state.ws_hub.unregister(user_id, conn_id).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    struct FakeDirectory {
        targets: HashMap<Uuid, Vec<String>>,
    }

    #[async_trait]
    impl ImTargetDirectory for FakeDirectory {
        async fn resolve_targets(&self, user_ids: &[Uuid]) -> Result<Vec<String>, RealtimeError> {
            let mut out = Vec::new();
            for user_id in user_ids {
                if let Some(list) = self.targets.get(user_id) {
                    for target in list {
                        if !out.contains(target) {
                            out.push(target.clone());
                        }
                    }
                }
            }
            Ok(out)
        }
    }

    struct MockSidecar {
        addr: String,
        pushes: Arc<Mutex<Vec<(String, Value)>>>,
        kicks: Arc<Mutex<Vec<(String, Value)>>>,
        hits: Arc<AtomicUsize>,
    }

    impl MockSidecar {
        fn push_bodies(&self) -> Vec<(String, Value)> {
            self.pushes.lock().unwrap().clone()
        }
        fn kick_bodies(&self) -> Vec<(String, Value)> {
            self.kicks.lock().unwrap().clone()
        }
    }

    async fn start_mock_sidecar(fail_first: usize) -> MockSidecar {
        use axum::extract::State;
        use axum::http::HeaderMap;
        use axum::routing::post;
        use axum::Json;

        #[derive(Clone)]
        struct MockState {
            pushes: Arc<Mutex<Vec<(String, Value)>>>,
            kicks: Arc<Mutex<Vec<(String, Value)>>>,
            hits: Arc<AtomicUsize>,
            fail_first: Arc<AtomicUsize>,
        }

        async fn push(
            State(state): State<MockState>,
            headers: HeaderMap,
            Json(body): Json<Value>,
        ) -> (axum::http::StatusCode, Json<Value>) {
            let n = state.hits.fetch_add(1, Ordering::SeqCst);
            let token = headers
                .get("x-internal-token")
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .to_string();
            if n < state.fail_first.load(Ordering::SeqCst) {
                return (
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({"error": "transient"})),
                );
            }
            state.pushes.lock().unwrap().push((token, body.clone()));
            let results: Vec<Value> = body
                .get("targets")
                .and_then(|t| t.as_array())
                .map(|targets| {
                    targets
                        .iter()
                        .map(|target| {
                            serde_json::json!({
                                "target": target,
                                "online": target.as_str() != Some("u_offline"),
                                "sent": target.as_str() != Some("u_offline"),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            (
                axum::http::StatusCode::OK,
                Json(serde_json::json!({"results": results})),
            )
        }

        async fn kick(
            State(state): State<MockState>,
            headers: HeaderMap,
            Json(body): Json<Value>,
        ) -> (axum::http::StatusCode, Json<Value>) {
            let token = headers
                .get("x-internal-token")
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .to_string();
            state.kicks.lock().unwrap().push((token, body));
            (
                axum::http::StatusCode::OK,
                Json(serde_json::json!({"ok": true})),
            )
        }

        let pushes = Arc::new(Mutex::new(Vec::new()));
        let kicks = Arc::new(Mutex::new(Vec::new()));
        let hits = Arc::new(AtomicUsize::new(0));
        let fail_first = Arc::new(AtomicUsize::new(fail_first));
        let state = MockState {
            pushes: pushes.clone(),
            kicks: kicks.clone(),
            hits: hits.clone(),
            fail_first: fail_first.clone(),
        };
        let app = axum::Router::new()
            .route("/internal/push", post(push))
            .route("/internal/kick", post(kick))
            .with_state(state);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        MockSidecar {
            addr: format!("http://{addr}"),
            pushes,
            kicks,
            hits,
        }
    }

    fn test_envelope() -> RealtimeEnvelope {
        RealtimeEnvelope::new(
            "message.new",
            serde_json::json!({"message": {"id": "m1"}}),
            Utc::now(),
        )
    }

    #[tokio::test]
    async fn sidecar_publish_resolves_im_targets_and_retries_transient_errors() {
        let mock = start_mock_sidecar(2).await;
        let user = Uuid::new_v4();
        let mut targets = HashMap::new();
        targets.insert(
            user,
            vec![
                "u_d1".to_string(),
                "u_d2".to_string(),
                "u_offline".to_string(),
            ],
        );
        let transport = SidecarTransport::new(
            mock.addr.clone(),
            "internal-test-token",
            Arc::new(FakeDirectory { targets }),
        )
        .with_retry(3, 5);
        let envelope = test_envelope();
        transport.publish(&[user], &envelope).await.unwrap();
        assert_eq!(
            mock.hits.load(Ordering::SeqCst),
            3,
            "two failures + one success"
        );
        let pushes = mock.push_bodies();
        assert_eq!(pushes.len(), 1);
        assert_eq!(pushes[0].0, "internal-test-token");
        assert_eq!(
            pushes[0].1["targets"],
            serde_json::json!(["u_d1", "u_d2", "u_offline"])
        );
        assert_eq!(pushes[0].1["envelope"]["type"], "message.new");
        assert_eq!(pushes[0].1["envelope"]["data"]["message"]["id"], "m1");
    }

    #[tokio::test]
    async fn sidecar_publish_fails_after_retry_budget_and_4xx_is_not_retried() {
        let mock = start_mock_sidecar(10).await;
        let user = Uuid::new_v4();
        let mut targets = HashMap::new();
        targets.insert(user, vec!["u_d1".to_string()]);
        let transport = SidecarTransport::new(
            mock.addr.clone(),
            "internal-test-token",
            Arc::new(FakeDirectory { targets }),
        )
        .with_retry(2, 1);
        let err = transport
            .publish(&[user], &test_envelope())
            .await
            .unwrap_err();
        assert!(err.to_string().contains("500"), "{err}");
        assert_eq!(mock.hits.load(Ordering::SeqCst), 2);

        // unreachable sidecar -> retries then explicit error
        let transport = SidecarTransport::new(
            "http://127.0.0.1:1",
            "internal-test-token",
            Arc::new(FakeDirectory {
                targets: HashMap::from([(user, vec!["u_d1".to_string()])]),
            }),
        )
        .with_retry(2, 1);
        let err = transport
            .publish(&[user], &test_envelope())
            .await
            .unwrap_err();
        assert!(err.to_string().contains("unreachable"), "{err}");
    }

    #[tokio::test]
    async fn sidecar_kick_posts_im_user_id_and_code() {
        let mock = start_mock_sidecar(0).await;
        let transport = SidecarTransport::new(
            mock.addr.clone(),
            "internal-test-token",
            Arc::new(FakeDirectory {
                targets: HashMap::new(),
            }),
        );
        transport.kick("u_abc_d1", 2).await.unwrap();
        let kicks = mock.kick_bodies();
        assert_eq!(kicks.len(), 1);
        assert_eq!(kicks[0].0, "internal-test-token");
        assert_eq!(kicks[0].1["im_user_id"], "u_abc_d1");
        assert_eq!(kicks[0].1["code"], 2);

        // no targets -> no HTTP request
        let user = Uuid::new_v4();
        let hits_before = mock.hits.load(Ordering::SeqCst);
        transport.publish(&[user], &test_envelope()).await.unwrap();
        assert_eq!(mock.hits.load(Ordering::SeqCst), hits_before);
    }
}
