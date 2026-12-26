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
use tokio::sync::{mpsc, RwLock};
use uuid::Uuid;

use crate::auth::extractor::{authenticate_token, bearer_token};
use crate::error::{AppError, AppResult};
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

/// P2 MobileIMSDK sidecar HTTP bridge (`POST /internal/push`).
pub struct SidecarTransport {
    base_url: String,
    internal_token: String,
    http: reqwest::Client,
}

impl SidecarTransport {
    pub fn new(base_url: impl Into<String>, internal_token: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            internal_token: internal_token.into(),
            http: reqwest::Client::new(),
        }
    }
}

#[async_trait]
impl RealtimeTransport for SidecarTransport {
    async fn publish(
        &self,
        recipients: &[Uuid],
        envelope: &RealtimeEnvelope,
    ) -> Result<(), RealtimeError> {
        let targets = self
            .http
            .get(format!("{}/internal/healthz", self.base_url))
            .header("X-Internal-Token", &self.internal_token)
            .send()
            .await
            .map_err(|e| RealtimeError::Publish(format!("sidecar unreachable: {e}")))?;
        let _ = targets;
        let _ = recipients;
        let body = serde_json::json!({ "targets": recipients, "envelope": envelope });
        let resp = self
            .http
            .post(format!("{}/internal/push", self.base_url))
            .header("X-Internal-Token", &self.internal_token)
            .json(&body)
            .send()
            .await
            .map_err(|e| RealtimeError::Publish(format!("sidecar push failed: {e}")))?;
        if !resp.status().is_success() {
            return Err(RealtimeError::Publish(format!(
                "sidecar returned {}",
                resp.status()
            )));
        }
        Ok(())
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
