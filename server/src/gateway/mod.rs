//! Host-side `sandbox-gateway` (P2, docs/architecture.md §6.4).
//!
//! The gateway is the only process that holds model provider credentials.
//! Sandboxes call it with a short-lived `SANDBOX_TOKEN` (HS256 JWT, aud =
//! `sandbox-gateway`, sub = virtual contact id, run_id, allow_tools, tools,
//! net_allow):
//! - `POST /internal/sandbox/v1/llm/chat`: verify token, enforce
//!   `allow_tools` / tool allowlist (403 `tool_not_allowed`), inject provider
//!   key + model, rate-limit per contact, forward to the OpenAI-compatible
//!   provider (plain JSON or SSE passthrough), audit the call.
//! - `POST /internal/sandbox/v1/http/fetch`: `GET/POST/HEAD` only, domain
//!   allowlist (global `SANDBOX_NET_ALLOW` + LLM host + token `net_allow`),
//!   DNS-resolved IP must be public (SSRF guard), body capped at 2 MiB,
//!   redirects disabled, audited.
//! - Forward proxy `:3128` (see `proxy.rs`): `CONNECT`/absolute-form HTTP,
//!   `Proxy-Authorization` carries the sandbox token (Bearer or Basic
//!   username), same allowlist/SSRF checks, host-only audit.
//! - `GET /internal/sandbox/v1/healthz`: liveness (unauthenticated).
//! - `POST /internal/llm/complete` / `/internal/llm/embed`: internal service
//!   endpoints (`X-Internal-Token` + `X-Service: api|worker`) for memory
//!   extraction / distillation / embeddings.

pub mod proxy;

use std::collections::{HashMap, HashSet, VecDeque};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine as _;
use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use url::Url;
use uuid::Uuid;

pub use crate::services::sandbox_token::{SandboxClaims, SandboxJwtService};

pub const MAX_FETCH_BODY_BYTES: usize = 2 * 1024 * 1024;
pub const DEFAULT_LLM_TIMEOUT_MS: u64 = 60_000;
pub const DEFAULT_RPM_PER_CONTACT: u32 = 20;
pub const DEFAULT_DAILY_TOKENS_PER_CONTACT: u64 = 200_000;
/// Lifetime of a per-run creator BYOK credential registered by the worker.
pub const RUN_KEY_TTL_SECS: u64 = 900;

/// Gateway configuration (all secrets come from environment variables only;
/// never persisted into sandbox containers).
#[derive(Debug, Clone)]
pub struct GatewayConfig {
    pub listen_addr: String,
    pub proxy_listen_addr: String,
    pub sandbox_jwt_secret: String,
    pub internal_token: String,
    pub llm_base_url: Option<String>,
    pub llm_api_key: Option<String>,
    pub llm_model: String,
    pub llm_embedding_model: String,
    pub llm_timeout_ms: u64,
    pub llm_max_output_tokens: Option<u32>,
    pub sandbox_net_allow: Vec<String>,
    pub llm_rpm_per_contact: u32,
    pub llm_daily_tokens_per_contact: u64,
    pub redis_url: Option<String>,
    /// Worker internal tool-exec endpoint (`http://worker:8091`); when set,
    /// sandbox `workspace_*` tool calls are forwarded there after token and
    /// allow_tools/tool-whitelist validation.
    pub sandbox_tool_url: Option<String>,
    pub sandbox_tool_timeout_ms: u64,
    /// Test-only escape hatch for SSRF checks (default false; never read from env).
    pub allow_private_targets: bool,
    /// Test-only escape hatch allowing arbitrary proxy ports (default false; prod allows 80/443).
    pub allow_any_proxy_port: bool,
    pub audit_capacity: usize,
}

impl GatewayConfig {
    pub fn from_env() -> anyhow::Result<Self> {
        let sandbox_jwt_secret = env_opt("SANDBOX_JWT_SECRET")
            .or_else(|| env_opt("GATEWAY_SIGNING_KEY"))
            .ok_or_else(|| {
                anyhow::anyhow!("SANDBOX_JWT_SECRET (or GATEWAY_SIGNING_KEY) is required")
            })?;
        if sandbox_jwt_secret.len() < 32 {
            anyhow::bail!("SANDBOX_JWT_SECRET must be at least 32 characters long");
        }
        let internal_token = env_opt("INTERNAL_TOKEN")
            .or_else(|| env_opt("GATEWAY_INTERNAL_TOKEN"))
            .ok_or_else(|| {
                anyhow::anyhow!("INTERNAL_TOKEN (or GATEWAY_INTERNAL_TOKEN) is required")
            })?;
        let sandbox_net_allow = env_opt("SANDBOX_NET_ALLOW")
            .map(|raw| {
                raw.split([',', ' ', '\n'])
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_ascii_lowercase())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let llm_base_url = env_opt("LLM_BASE_URL").map(|u| u.trim_end_matches('/').to_string());
        if let Some(base) = &llm_base_url {
            Url::parse(base).map_err(|e| anyhow::anyhow!("invalid LLM_BASE_URL: {e}"))?;
        }
        Ok(Self {
            listen_addr: env_opt("GATEWAY_LISTEN_ADDR")
                .unwrap_or_else(|| "0.0.0.0:8090".to_string()),
            proxy_listen_addr: env_opt("GATEWAY_PROXY_LISTEN_ADDR")
                .unwrap_or_else(|| "0.0.0.0:3128".to_string()),
            sandbox_jwt_secret,
            internal_token,
            llm_base_url,
            llm_api_key: env_opt("LLM_API_KEY"),
            llm_model: env_opt("LLM_MODEL").unwrap_or_default(),
            llm_embedding_model: env_opt("LLM_EMBEDDING_MODEL").unwrap_or_default(),
            llm_timeout_ms: env_parse("LLM_TIMEOUT_MS", DEFAULT_LLM_TIMEOUT_MS)?,
            llm_max_output_tokens: env_opt("LLM_MAX_OUTPUT_TOKENS")
                .map(|raw| raw.parse::<u32>())
                .transpose()
                .map_err(|e| anyhow::anyhow!("invalid LLM_MAX_OUTPUT_TOKENS: {e}"))?,
            sandbox_net_allow,
            llm_rpm_per_contact: env_parse("LLM_RPM_PER_CONTACT", DEFAULT_RPM_PER_CONTACT)?,
            llm_daily_tokens_per_contact: env_parse(
                "LLM_DAILY_TOKENS_PER_CONTACT",
                DEFAULT_DAILY_TOKENS_PER_CONTACT,
            )?,
            redis_url: env_opt("REDIS_URL"),
            sandbox_tool_url: env_opt("SANDBOX_TOOL_URL")
                .map(|u| u.trim_end_matches('/').to_string()),
            sandbox_tool_timeout_ms: env_parse("SANDBOX_TOOL_TIMEOUT_MS", 30_000u64)?,
            allow_private_targets: false,
            allow_any_proxy_port: false,
            audit_capacity: 1024,
        })
    }

    pub fn for_tests() -> Self {
        Self {
            listen_addr: "127.0.0.1:0".to_string(),
            proxy_listen_addr: "127.0.0.1:0".to_string(),
            sandbox_jwt_secret: "sandbox-gateway-test-secret-0123456789".to_string(),
            internal_token: "test-internal-token".to_string(),
            llm_base_url: Some("http://llm.stub/v1".to_string()),
            llm_api_key: Some("sk-test-provider-key".to_string()),
            llm_model: "test-model".to_string(),
            llm_embedding_model: "test-embedding".to_string(),
            llm_timeout_ms: 5_000,
            llm_max_output_tokens: Some(1024),
            sandbox_net_allow: vec!["api.example.com".to_string()],
            llm_rpm_per_contact: 20,
            llm_daily_tokens_per_contact: 200_000,
            redis_url: None,
            sandbox_tool_url: None,
            sandbox_tool_timeout_ms: 30_000,
            allow_private_targets: false,
            allow_any_proxy_port: false,
            audit_capacity: 1024,
        }
    }

    /// Global allowlist: configured domains + the LLM provider host (if any).
    pub fn global_allowlist(&self) -> Vec<String> {
        let mut hosts: Vec<String> = self
            .sandbox_net_allow
            .iter()
            .map(|h| normalize_host(h))
            .collect();
        if let Some(base) = &self.llm_base_url {
            if let Ok(url) = Url::parse(base) {
                if let Some(host) = url.host_str() {
                    hosts.push(normalize_host(host));
                }
            }
        }
        hosts
    }

    /// Host allowlist check: global allowlist + claims `net_allow`.
    pub fn is_host_allowed(&self, host: &str, claims: &SandboxClaims) -> bool {
        let host = normalize_host(host);
        if host.is_empty() {
            return false;
        }
        self.global_allowlist()
            .iter()
            .chain(claims.net_allow.iter())
            .any(|pattern| host_matches(&host, pattern))
    }

    pub fn is_ip_allowed(&self, ip: IpAddr) -> bool {
        self.allow_private_targets || !is_forbidden_ip(ip)
    }
}

fn env_opt(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn env_parse<T: std::str::FromStr>(key: &str, default: T) -> anyhow::Result<T>
where
    T::Err: std::fmt::Display,
{
    match env_opt(key) {
        None => Ok(default),
        Some(raw) => raw
            .parse::<T>()
            .map_err(|e| anyhow::anyhow!("invalid {key}: {e}")),
    }
}

pub fn normalize_host(raw: &str) -> String {
    raw.trim()
        .trim_end_matches('.')
        .to_ascii_lowercase()
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .split('/')
        .next()
        .unwrap_or_default()
        .split(':')
        .next()
        .unwrap_or_default()
        .to_string()
}

/// Exact host or explicit wildcard (`*.example.com` matches subdomains only).
pub fn host_matches(host: &str, pattern: &str) -> bool {
    let host = normalize_host(host);
    let pattern = normalize_host(pattern);
    if pattern.is_empty() {
        return false;
    }
    if let Some(suffix) = pattern.strip_prefix("*.") {
        host.ends_with(&format!(".{suffix}")) && host.len() > suffix.len() + 1
    } else {
        host == pattern
    }
}

pub fn is_forbidden_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_forbidden_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_forbidden_v4(mapped);
            }
            let seg0 = v6.segments()[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (seg0 & 0xfe00) == 0xfc00 // unique local fc00::/7
                || (seg0 & 0xffc0) == 0xfe80 // link local fe80::/10
        }
    }
}

fn is_forbidden_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || o[0] == 0
        || (o[0] == 100 && (64..=127).contains(&o[1])) // CGNAT 100.64/10
}

// ---------------------------------------------------------------------------
// Audit
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEntry {
    pub ts: DateTime<Utc>,
    pub action: String,
    pub contact_id: Option<Uuid>,
    pub run_id: Option<Uuid>,
    pub target: String,
    pub outcome: String,
    pub detail: Value,
}

pub struct AuditLog {
    entries: Mutex<VecDeque<AuditEntry>>,
    capacity: usize,
}

impl AuditLog {
    pub fn new(capacity: usize) -> Self {
        Self {
            entries: Mutex::new(VecDeque::with_capacity(capacity.max(1))),
            capacity: capacity.max(1),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &self,
        action: &str,
        contact_id: Option<Uuid>,
        run_id: Option<Uuid>,
        target: impl Into<String>,
        outcome: &str,
        detail: Value,
    ) {
        let target = target.into();
        tracing::info!(
            target: "sandbox_gateway_audit",
            action,
            contact_id = ?contact_id,
            run_id = ?run_id,
            target = %target,
            outcome,
            detail = %detail,
            "sandbox gateway audit"
        );
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if entries.len() >= self.capacity {
            entries.pop_front();
        }
        entries.push_back(AuditEntry {
            ts: Utc::now(),
            action: action.to_string(),
            contact_id,
            run_id,
            target,
            outcome: outcome.to_string(),
            detail,
        });
    }

    pub fn entries(&self) -> Vec<AuditEntry> {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .cloned()
            .collect()
    }
}

// ---------------------------------------------------------------------------
// Quota (per-contact RPM + daily tokens; Redis when configured, else memory)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct QuotaError {
    pub code: &'static str,
    pub message: String,
}

#[async_trait]
pub trait QuotaTracker: Send + Sync {
    async fn check_rpm(&self, contact_id: Uuid) -> Result<(), QuotaError>;
    async fn check_daily_tokens(&self, contact_id: Uuid) -> Result<(), QuotaError>;
    async fn add_tokens(&self, contact_id: Uuid, tokens: u64);
}

#[derive(Default)]
struct MemoryQuotaInner {
    rpm: HashMap<Uuid, VecDeque<Instant>>,
    daily: HashMap<(Uuid, String), u64>,
}

pub struct MemoryQuotaTracker {
    rpm_limit: u32,
    daily_token_limit: u64,
    inner: Mutex<MemoryQuotaInner>,
}

impl MemoryQuotaTracker {
    pub fn new(rpm_limit: u32, daily_token_limit: u64) -> Self {
        Self {
            rpm_limit,
            daily_token_limit,
            inner: Mutex::new(MemoryQuotaInner::default()),
        }
    }
}

fn quota_exceeded(message: &str) -> QuotaError {
    QuotaError {
        code: "quota_exceeded",
        message: message.to_string(),
    }
}

fn day_key() -> String {
    Utc::now().format("%Y%m%d").to_string()
}

#[async_trait]
impl QuotaTracker for MemoryQuotaTracker {
    async fn check_rpm(&self, contact_id: Uuid) -> Result<(), QuotaError> {
        if self.rpm_limit == 0 {
            return Ok(());
        }
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let window = inner.rpm.entry(contact_id).or_default();
        while let Some(front) = window.front() {
            if now.duration_since(*front) >= Duration::from_secs(60) {
                window.pop_front();
            } else {
                break;
            }
        }
        if window.len() as u32 >= self.rpm_limit {
            return Err(quota_exceeded(
                "per-contact requests-per-minute quota exceeded",
            ));
        }
        window.push_back(now);
        Ok(())
    }

    async fn check_daily_tokens(&self, contact_id: Uuid) -> Result<(), QuotaError> {
        if self.daily_token_limit == 0 {
            return Ok(());
        }
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let used = inner
            .daily
            .get(&(contact_id, day_key()))
            .copied()
            .unwrap_or(0);
        if used >= self.daily_token_limit {
            return Err(quota_exceeded("per-contact daily token quota exceeded"));
        }
        Ok(())
    }

    async fn add_tokens(&self, contact_id: Uuid, tokens: u64) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let key = (contact_id, day_key());
        *inner.daily.entry(key).or_insert(0) += tokens;
    }
}

pub struct RedisQuotaTracker {
    client: redis::Client,
    rpm_limit: u32,
    daily_token_limit: u64,
}

impl RedisQuotaTracker {
    pub fn new(redis_url: &str, rpm_limit: u32, daily_token_limit: u64) -> Result<Self, String> {
        let client =
            redis::Client::open(redis_url).map_err(|e| format!("invalid REDIS_URL: {e}"))?;
        Ok(Self {
            client,
            rpm_limit,
            daily_token_limit,
        })
    }

    async fn conn(&self) -> Option<redis::aio::MultiplexedConnection> {
        self.client.get_multiplexed_async_connection().await.ok()
    }
}

#[async_trait]
impl QuotaTracker for RedisQuotaTracker {
    async fn check_rpm(&self, contact_id: Uuid) -> Result<(), QuotaError> {
        if self.rpm_limit == 0 {
            return Ok(());
        }
        let Some(mut conn) = self.conn().await else {
            tracing::warn!("redis unavailable, quota check fails open");
            return Ok(());
        };
        let minute = Utc::now().timestamp() / 60;
        let key = format!("gw:rpm:{contact_id}:{minute}");
        let count: Result<i64, redis::RedisError> =
            redis::cmd("INCR").arg(&key).query_async(&mut conn).await;
        match count {
            Ok(n) => {
                if n == 1 {
                    let _: Result<i64, _> = redis::cmd("EXPIRE")
                        .arg(&key)
                        .arg(120)
                        .query_async(&mut conn)
                        .await;
                }
                if n > self.rpm_limit as i64 {
                    Err(quota_exceeded(
                        "per-contact requests-per-minute quota exceeded",
                    ))
                } else {
                    Ok(())
                }
            }
            Err(err) => {
                tracing::warn!(error = %err, "redis quota increment failed, failing open");
                Ok(())
            }
        }
    }

    async fn check_daily_tokens(&self, contact_id: Uuid) -> Result<(), QuotaError> {
        if self.daily_token_limit == 0 {
            return Ok(());
        }
        let Some(mut conn) = self.conn().await else {
            return Ok(());
        };
        let key = format!("gw:tokens:{contact_id}:{}", day_key());
        let used: Result<Option<i64>, redis::RedisError> =
            redis::cmd("GET").arg(&key).query_async(&mut conn).await;
        match used {
            Ok(Some(n)) if n as u64 >= self.daily_token_limit => {
                Err(quota_exceeded("per-contact daily token quota exceeded"))
            }
            _ => Ok(()),
        }
    }

    async fn add_tokens(&self, contact_id: Uuid, tokens: u64) {
        if tokens == 0 {
            return;
        }
        let Some(mut conn) = self.conn().await else {
            return;
        };
        let key = format!("gw:tokens:{contact_id}:{}", day_key());
        let _: Result<i64, _> = redis::cmd("INCRBY")
            .arg(&key)
            .arg(tokens)
            .query_async(&mut conn)
            .await;
        let _: Result<i64, _> = redis::cmd("EXPIRE")
            .arg(&key)
            .arg(172_800)
            .query_async(&mut conn)
            .await;
    }
}

// ---------------------------------------------------------------------------
// Upstream LLM + HTTP fetch abstractions (injectable for tests)
// ---------------------------------------------------------------------------

pub enum UpstreamBody {
    Full(Bytes),
    Stream(futures_util::stream::BoxStream<'static, Result<Bytes, String>>),
}

pub struct UpstreamResponse {
    pub status: u16,
    pub content_type: Option<String>,
    pub body: UpstreamBody,
}

#[derive(Debug, Clone, thiserror::Error)]
pub enum UpstreamError {
    #[error("LLM upstream is not configured: {0}")]
    NotConfigured(String),
    #[error("LLM upstream timed out")]
    Timeout,
    #[error("LLM upstream request failed: {0}")]
    Network(String),
}

#[async_trait]
pub trait LlmUpstream: Send + Sync {
    async fn request(
        &self,
        endpoint: &str,
        body: Value,
        api_key: &str,
    ) -> Result<UpstreamResponse, UpstreamError>;
}

pub struct ReqwestLlmUpstream {
    client: reqwest::Client,
    base_url: Option<String>,
    timeout: Duration,
}

impl ReqwestLlmUpstream {
    pub fn new(base_url: Option<String>, timeout_ms: u64) -> anyhow::Result<Self> {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self {
            client,
            base_url: base_url.map(|u| u.trim_end_matches('/').to_string()),
            timeout: Duration::from_millis(timeout_ms.max(1)),
        })
    }
}

#[async_trait]
impl LlmUpstream for ReqwestLlmUpstream {
    async fn request(
        &self,
        endpoint: &str,
        body: Value,
        api_key: &str,
    ) -> Result<UpstreamResponse, UpstreamError> {
        let base = self
            .base_url
            .as_deref()
            .ok_or_else(|| UpstreamError::NotConfigured("LLM_BASE_URL is not set".into()))?;
        let url = format!("{base}/{endpoint}");
        let mut req = self
            .client
            .post(&url)
            .timeout(self.timeout)
            .header(CONTENT_TYPE, "application/json")
            .json(&body);
        if !api_key.is_empty() {
            req = req.header(AUTHORIZATION, format!("Bearer {api_key}"));
        }
        let resp = match req.send().await {
            Ok(resp) => resp,
            Err(err) if err.is_timeout() => return Err(UpstreamError::Timeout),
            Err(err) => return Err(UpstreamError::Network(err.to_string())),
        };
        let status = resp.status().as_u16();
        let content_type = resp
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let is_stream = content_type
            .as_deref()
            .map(|ct| ct.contains("text/event-stream"))
            .unwrap_or(false);
        if is_stream && resp.status().is_success() {
            let stream = resp
                .bytes_stream()
                .map(|chunk| chunk.map_err(|e| e.to_string()))
                .boxed();
            Ok(UpstreamResponse {
                status,
                content_type,
                body: UpstreamBody::Stream(stream),
            })
        } else {
            let bytes = resp
                .bytes()
                .await
                .map_err(|e| UpstreamError::Network(e.to_string()))?;
            Ok(UpstreamResponse {
                status,
                content_type,
                body: UpstreamBody::Full(bytes),
            })
        }
    }
}

/// Upstream used when no LLM is configured: returns explicit 503 errors.
pub struct NotConfiguredUpstream;

#[async_trait]
impl LlmUpstream for NotConfiguredUpstream {
    async fn request(
        &self,
        _endpoint: &str,
        _body: Value,
        _api_key: &str,
    ) -> Result<UpstreamResponse, UpstreamError> {
        Err(UpstreamError::NotConfigured(
            "LLM_BASE_URL / LLM_API_KEY are not configured".to_string(),
        ))
    }
}

#[derive(Debug, Clone)]
pub struct FetchRequest {
    pub url: Url,
    pub method: Method,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    pub timeout: Duration,
    pub resolved: Vec<SocketAddr>,
}

#[derive(Debug, Clone)]
pub struct FetchResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub truncated: bool,
    pub duration_ms: u64,
}

#[async_trait]
pub trait HttpFetcher: Send + Sync {
    async fn fetch(&self, req: FetchRequest) -> Result<FetchResponse, String>;
}

pub struct ReqwestFetcher;

#[async_trait]
impl HttpFetcher for ReqwestFetcher {
    async fn fetch(&self, req: FetchRequest) -> Result<FetchResponse, String> {
        let started = Instant::now();
        let host = req
            .url
            .host_str()
            .ok_or_else(|| "url missing host".to_string())?;
        // Build a per-request client pinned to the already-vetted resolved IP
        // (defeats DNS rebinding) and with redirects disabled (no SSRF hops).
        let mut builder = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(req.timeout);
        for addr in &req.resolved {
            builder = builder.resolve(host, *addr);
        }
        let client = builder.build().map_err(|e| e.to_string())?;
        let mut headers = reqwest::header::HeaderMap::new();
        for (k, v) in &req.headers {
            if let (Ok(name), Ok(value)) = (
                HeaderName::from_bytes(k.as_bytes()),
                HeaderValue::from_str(v),
            ) {
                headers.insert(name, value);
            }
        }
        let method = reqwest::Method::from_bytes(req.method.as_str().as_bytes())
            .map_err(|e| e.to_string())?;
        let mut builder = client.request(method, req.url.clone()).headers(headers);
        if let Some(body) = req.body {
            builder = builder.body(body);
        }
        let resp = builder.send().await.map_err(|e| e.to_string())?;
        let status = resp.status().as_u16();
        let resp_headers: Vec<(String, String)> = resp
            .headers()
            .iter()
            .map(|(k, v)| {
                (
                    k.as_str().to_string(),
                    v.to_str().unwrap_or_default().to_string(),
                )
            })
            .collect();
        let mut body = Vec::new();
        let mut truncated = false;
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| e.to_string())?;
            if body.len() >= MAX_FETCH_BODY_BYTES {
                truncated = true;
                break;
            }
            let remaining = MAX_FETCH_BODY_BYTES - body.len();
            if chunk.len() > remaining {
                truncated = true;
            }
            body.extend_from_slice(&chunk[..chunk.len().min(remaining)]);
        }
        Ok(FetchResponse {
            status,
            headers: resp_headers,
            body,
            truncated,
            duration_ms: started.elapsed().as_millis() as u64,
        })
    }
}

#[async_trait]
pub trait HostResolver: Send + Sync {
    async fn resolve(&self, host: &str, port: u16) -> Result<Vec<IpAddr>, String>;
}

pub struct SystemResolver;

#[async_trait]
impl HostResolver for SystemResolver {
    async fn resolve(&self, host: &str, port: u16) -> Result<Vec<IpAddr>, String> {
        let addrs = tokio::net::lookup_host((host, port))
            .await
            .map_err(|e| format!("dns resolution failed for {host}: {e}"))?;
        let ips: Vec<IpAddr> = addrs.map(|a| a.ip()).collect();
        if ips.is_empty() {
            return Err(format!("dns resolution returned no addresses for {host}"));
        }
        Ok(ips)
    }
}

// ---------------------------------------------------------------------------
// Gateway state + router
// ---------------------------------------------------------------------------

/// Request forwarded to the worker's host-side workspace tool executor. The
/// identity fields come from the verified `SANDBOX_TOKEN`, never from the
/// sandbox request body.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolExecRequest {
    pub contact_id: Uuid,
    pub run_id: Uuid,
    pub tool: String,
    pub args: Value,
}

/// Host-side tool dispatcher (`workspace_*` tools are executed by the worker
/// against the contact's persistent workspace directory).
#[async_trait]
pub trait ToolDispatcher: Send + Sync {
    async fn execute(&self, request: ToolExecRequest) -> Result<Value, String>;
}

pub struct DisabledToolDispatcher;

#[async_trait]
impl ToolDispatcher for DisabledToolDispatcher {
    async fn execute(&self, _request: ToolExecRequest) -> Result<Value, String> {
        Err("tool backend is not configured (SANDBOX_TOOL_URL)".to_string())
    }
}

pub struct HttpToolDispatcher {
    base_url: String,
    internal_token: String,
    http: reqwest::Client,
}

impl HttpToolDispatcher {
    pub fn new(
        base_url: impl Into<String>,
        internal_token: impl Into<String>,
        timeout_ms: u64,
    ) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_millis(timeout_ms.max(1_000)))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            internal_token: internal_token.into(),
            http,
        }
    }
}

#[async_trait]
impl ToolDispatcher for HttpToolDispatcher {
    async fn execute(&self, request: ToolExecRequest) -> Result<Value, String> {
        let url = format!("{}/internal/sandbox/tools/exec", self.base_url);
        let resp = self
            .http
            .post(&url)
            .header("X-Internal-Token", &self.internal_token)
            .json(&request)
            .send()
            .await
            .map_err(|e| format!("tool backend request failed: {e}"))?;
        let status = resp.status();
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("tool backend response error: {e}"))?;
        let value: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        if !status.is_success() {
            let message = value
                .pointer("/error/message")
                .and_then(Value::as_str)
                .unwrap_or("tool backend request failed")
                .to_string();
            return Err(message);
        }
        Ok(value)
    }
}

/// Per-run creator BYOK credentials registered out-of-band by the worker
/// (`POST /internal/sandbox/v1/run-key`). Only the host gateway holds them;
/// the sandbox receives just the short-lived `SANDBOX_TOKEN` (run_id claim).
#[derive(Clone)]
pub struct RunKeyEntry {
    pub contact_id: Uuid,
    pub base_url: String,
    pub model: String,
    pub api_key: String,
    pub expires_at: Instant,
}

impl std::fmt::Debug for RunKeyEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RunKeyEntry")
            .field("contact_id", &self.contact_id)
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("api_key", &"<redacted>")
            .finish()
    }
}

pub struct GatewayState {
    pub config: GatewayConfig,
    pub sandbox_jwt: SandboxJwtService,
    pub quota: Arc<dyn QuotaTracker>,
    pub audit: Arc<AuditLog>,
    pub upstream: Arc<dyn LlmUpstream>,
    pub fetcher: Arc<dyn HttpFetcher>,
    pub resolver: Arc<dyn HostResolver>,
    pub tools: Arc<dyn ToolDispatcher>,
    /// `run_id -> creator BYOK credentials` (short TTL, host memory only).
    pub run_keys: Mutex<HashMap<Uuid, RunKeyEntry>>,
}

impl GatewayState {
    pub fn new(config: GatewayConfig) -> anyhow::Result<Arc<Self>> {
        let upstream: Arc<dyn LlmUpstream> = if config.llm_base_url.is_some() {
            Arc::new(ReqwestLlmUpstream::new(
                config.llm_base_url.clone(),
                config.llm_timeout_ms,
            )?)
        } else {
            Arc::new(NotConfiguredUpstream)
        };
        let quota: Arc<dyn QuotaTracker> =
            match config.redis_url.as_deref().filter(|s| !s.trim().is_empty()) {
                Some(url) => Arc::new(
                    RedisQuotaTracker::new(
                        url,
                        config.llm_rpm_per_contact,
                        config.llm_daily_tokens_per_contact,
                    )
                    .map_err(anyhow::Error::msg)?,
                ),
                None => Arc::new(MemoryQuotaTracker::new(
                    config.llm_rpm_per_contact,
                    config.llm_daily_tokens_per_contact,
                )),
            };
        let tools: Arc<dyn ToolDispatcher> = match config.sandbox_tool_url.as_deref() {
            Some(url) if !url.trim().is_empty() => Arc::new(HttpToolDispatcher::new(
                url,
                config.internal_token.clone(),
                config.sandbox_tool_timeout_ms,
            )),
            _ => Arc::new(DisabledToolDispatcher),
        };
        Self::with_parts_and_tools(
            config,
            Arc::new(ReqwestFetcher),
            Arc::new(SystemResolver),
            upstream,
            quota,
            tools,
        )
    }

    pub fn with_parts(
        config: GatewayConfig,
        fetcher: Arc<dyn HttpFetcher>,
        resolver: Arc<dyn HostResolver>,
        upstream: Arc<dyn LlmUpstream>,
        quota: Arc<dyn QuotaTracker>,
    ) -> anyhow::Result<Arc<Self>> {
        Self::with_parts_and_tools(
            config,
            fetcher,
            resolver,
            upstream,
            quota,
            Arc::new(DisabledToolDispatcher),
        )
    }

    pub fn with_parts_and_tools(
        config: GatewayConfig,
        fetcher: Arc<dyn HttpFetcher>,
        resolver: Arc<dyn HostResolver>,
        upstream: Arc<dyn LlmUpstream>,
        quota: Arc<dyn QuotaTracker>,
        tools: Arc<dyn ToolDispatcher>,
    ) -> anyhow::Result<Arc<Self>> {
        let sandbox_jwt = SandboxJwtService::new(&config.sandbox_jwt_secret, 900);
        let audit = Arc::new(AuditLog::new(config.audit_capacity));
        Ok(Arc::new(Self {
            config,
            sandbox_jwt,
            quota,
            audit,
            upstream,
            fetcher,
            resolver,
            tools,
            run_keys: Mutex::new(HashMap::new()),
        }))
    }

    fn purge_run_keys(
        &self,
        now: Instant,
    ) -> std::sync::MutexGuard<'_, HashMap<Uuid, RunKeyEntry>> {
        let mut guard = self.run_keys.lock().unwrap_or_else(|e| e.into_inner());
        guard.retain(|_, entry| entry.expires_at > now);
        guard
    }

    pub fn put_run_key(&self, run_id: Uuid, entry: RunKeyEntry) {
        let mut guard = self.purge_run_keys(Instant::now());
        guard.insert(run_id, entry);
    }

    pub fn get_run_key(&self, contact_id: Uuid, run_id: Uuid) -> Option<RunKeyEntry> {
        let now = Instant::now();
        let guard = self.purge_run_keys(now);
        guard
            .get(&run_id)
            .filter(|entry| entry.contact_id == contact_id)
            .cloned()
    }
}

pub fn build_router(state: Arc<GatewayState>) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/internal/sandbox/v1/healthz", get(healthz))
        .route("/internal/sandbox/v1/llm/chat", post(llm_chat))
        .route("/internal/sandbox/v1/http/fetch", post(http_fetch))
        .route("/internal/sandbox/v1/tools/exec", post(tool_exec))
        .route("/internal/sandbox/v1/run-key", post(register_run_key))
        .route("/internal/llm/complete", post(internal_complete))
        .route("/internal/llm/embed", post(internal_embed))
        .with_state(state)
}

async fn healthz() -> Json<Value> {
    Json(json!({"status": "ok", "service": "sandbox-gateway"}))
}

fn gw_error(status: StatusCode, code: &str, message: impl Into<String>) -> Response {
    (
        status,
        Json(json!({"error": {"code": code, "message": message.into()}})),
    )
        .into_response()
}

fn gw_error_details(
    status: StatusCode,
    code: &str,
    message: impl Into<String>,
    details: Value,
) -> Response {
    (
        status,
        Json(json!({"error": {"code": code, "message": message.into(), "details": details}})),
    )
        .into_response()
}

fn auth_sandbox(state: &GatewayState, headers: &HeaderMap) -> Result<SandboxClaims, Response> {
    let token = headers
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|raw| {
            raw.strip_prefix("Bearer ")
                .or_else(|| raw.strip_prefix("bearer "))
        })
        .map(str::trim)
        .filter(|t| !t.is_empty());
    let Some(token) = token else {
        return Err(gw_error(
            StatusCode::UNAUTHORIZED,
            "invalid_token",
            "missing Authorization: Bearer <SANDBOX_TOKEN>",
        ));
    };
    state.sandbox_jwt.verify(token).map_err(|err| {
        let message = err.body(String::new()).error.message;
        gw_error(StatusCode::UNAUTHORIZED, err.code(), message)
    })
}

fn auth_internal(state: &GatewayState, headers: &HeaderMap) -> Result<String, Response> {
    let token = headers
        .get("x-internal-token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    if state.config.internal_token.is_empty() || token != state.config.internal_token {
        return Err(gw_error(
            StatusCode::UNAUTHORIZED,
            "invalid_internal_token",
            "missing or invalid X-Internal-Token",
        ));
    }
    let service = headers
        .get("x-service")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .trim()
        .to_string();
    if !matches!(service.as_str(), "api" | "worker") {
        return Err(gw_error(
            StatusCode::FORBIDDEN,
            "invalid_service",
            "X-Service must be api or worker",
        ));
    }
    Ok(service)
}

fn tool_names_from_body(body: &Map<String, Value>) -> Result<Vec<String>, Response> {
    match body.get("tools") {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => Ok(items
            .iter()
            .filter_map(|item| {
                item.get("function")
                    .and_then(|f| f.get("name"))
                    .or_else(|| item.get("name"))
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .collect()),
        Some(_) => Err(gw_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_error",
            "tools must be an array",
        )),
    }
}

fn validate_tools(claims: &SandboxClaims, body: &Map<String, Value>) -> Result<(), Response> {
    let names = tool_names_from_body(body)?;
    let tool_choice_present = body
        .get("tool_choice")
        .map(|tc| !tc.is_null() && tc.as_str() != Some("none"))
        .unwrap_or(false);
    if !claims.allow_tools {
        if !names.is_empty() || tool_choice_present {
            return Err(gw_error(
                StatusCode::FORBIDDEN,
                "tool_not_allowed",
                "tools are disabled for this run (allow_tools=false)",
            ));
        }
        return Ok(());
    }
    let allowed: HashSet<&str> = claims.tools.iter().map(|t| t.as_str()).collect();
    for name in &names {
        if !allowed.contains(name.as_str()) {
            return Err(gw_error_details(
                StatusCode::FORBIDDEN,
                "tool_not_allowed",
                format!("tool `{name}` is not allowed for this run"),
                json!({"tool": name}),
            ));
        }
    }
    if let Some(Value::Object(choice)) = body.get("tool_choice") {
        if let Some(name) = choice
            .get("function")
            .and_then(|f| f.get("name"))
            .or_else(|| choice.get("name"))
            .and_then(Value::as_str)
        {
            if !allowed.contains(name) {
                return Err(gw_error_details(
                    StatusCode::FORBIDDEN,
                    "tool_not_allowed",
                    format!("tool `{name}` is not allowed for this run"),
                    json!({"tool": name}),
                ));
            }
        }
    }
    Ok(())
}

fn extract_usage(value: &Value) -> (u64, u64) {
    let usage = value.get("usage");
    let prompt = usage
        .and_then(|u| u.get("prompt_tokens").or_else(|| u.get("input_tokens")))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let completion = usage
        .and_then(|u| {
            u.get("completion_tokens")
                .or_else(|| u.get("output_tokens"))
        })
        .and_then(Value::as_u64)
        .unwrap_or(0);
    (prompt, completion)
}

fn upstream_status_mapping(status: u16) -> (StatusCode, &'static str, String) {
    match status {
        429 => (
            StatusCode::TOO_MANY_REQUESTS,
            "llm_rate_limited",
            "upstream LLM rate limited the request".to_string(),
        ),
        408 | 504 => (
            StatusCode::GATEWAY_TIMEOUT,
            "llm_timeout",
            "upstream LLM timed out".to_string(),
        ),
        _ => (
            StatusCode::BAD_GATEWAY,
            "llm_error",
            format!("upstream LLM returned HTTP {status}"),
        ),
    }
}

fn inject_model(body: &mut Map<String, Value>, default_model: &str) -> String {
    let requested = body
        .get("model")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|m| !m.is_empty() && *m != "provider-default")
        .map(str::to_string);
    let model = requested.unwrap_or_else(|| default_model.to_string());
    if !model.is_empty() {
        body.insert("model".into(), Value::String(model.clone()));
    }
    model
}

fn clamp_max_tokens(body: &mut Map<String, Value>, cap: Option<u32>) {
    if let Some(cap) = cap {
        let requested = body
            .get("max_tokens")
            .or_else(|| body.get("max_completion_tokens"))
            .and_then(Value::as_u64)
            .unwrap_or(cap as u64)
            .clamp(1, cap as u64);
        body.insert("max_tokens".into(), json!(requested));
    }
}

#[allow(clippy::too_many_arguments)]
async fn forward_llm(
    state: &GatewayState,
    upstream: &Arc<dyn LlmUpstream>,
    api_key: &str,
    endpoint: &str,
    body: Map<String, Value>,
    action: &str,
    contact_id: Option<Uuid>,
    run_id: Option<Uuid>,
    target: &str,
    tool_names: &[String],
) -> Result<Response, Response> {
    let started = Instant::now();
    let stream_requested = body.get("stream").and_then(Value::as_bool).unwrap_or(false);
    let model = body
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    match upstream
        .request(endpoint, Value::Object(body), api_key)
        .await
    {
        Ok(resp) => {
            let status = StatusCode::from_u16(resp.status).unwrap_or(StatusCode::BAD_GATEWAY);
            if !status.is_success() {
                let (mapped, code, message) = upstream_status_mapping(resp.status);
                state.audit.record(
                    action,
                    contact_id,
                    run_id,
                    target,
                    "upstream_error",
                    json!({
                        "upstream_status": resp.status,
                        "model": model,
                        "tools": tool_names,
                        "duration_ms": started.elapsed().as_millis() as u64,
                    }),
                );
                return Err(gw_error(mapped, code, message));
            }
            match resp.body {
                UpstreamBody::Full(bytes) => {
                    let parsed: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
                    let (prompt_tokens, completion_tokens) = extract_usage(&parsed);
                    if let Some(contact_id) = contact_id {
                        state
                            .quota
                            .add_tokens(contact_id, prompt_tokens + completion_tokens)
                            .await;
                    }
                    state.audit.record(
                        action,
                        contact_id,
                        run_id,
                        target,
                        "ok",
                        json!({
                            "model": model,
                            "stream": false,
                            "tools": tool_names,
                            "prompt_tokens": prompt_tokens,
                            "completion_tokens": completion_tokens,
                            "duration_ms": started.elapsed().as_millis() as u64,
                        }),
                    );
                    let content_type = resp
                        .content_type
                        .unwrap_or_else(|| "application/json".to_string());
                    Ok(Response::builder()
                        .status(StatusCode::OK)
                        .header(CONTENT_TYPE, content_type)
                        .body(Body::from(bytes))
                        .unwrap_or_else(|_| {
                            gw_error(
                                StatusCode::INTERNAL_SERVER_ERROR,
                                "internal_error",
                                "response build failed",
                            )
                        }))
                }
                UpstreamBody::Stream(stream) => {
                    state.audit.record(
                        action,
                        contact_id,
                        run_id,
                        target,
                        "ok",
                        json!({
                            "model": model,
                            "stream": true,
                            "tools": tool_names,
                            "duration_ms": started.elapsed().as_millis() as u64,
                        }),
                    );
                    let content_type = resp
                        .content_type
                        .unwrap_or_else(|| "text/event-stream".to_string());
                    Ok(Response::builder()
                        .status(StatusCode::OK)
                        .header(CONTENT_TYPE, content_type)
                        .body(Body::from_stream(stream))
                        .unwrap_or_else(|_| {
                            gw_error(
                                StatusCode::INTERNAL_SERVER_ERROR,
                                "internal_error",
                                "response build failed",
                            )
                        }))
                }
            }
        }
        Err(UpstreamError::NotConfigured(message)) => {
            state.audit.record(
                action,
                contact_id,
                run_id,
                target,
                "not_configured",
                json!({"model": model, "tools": tool_names}),
            );
            Err(gw_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "llm_not_configured",
                message,
            ))
        }
        Err(UpstreamError::Timeout) => {
            state.audit.record(
                action,
                contact_id,
                run_id,
                target,
                "timeout",
                json!({"model": model, "stream": stream_requested, "tools": tool_names}),
            );
            Err(gw_error(
                StatusCode::GATEWAY_TIMEOUT,
                "llm_timeout",
                "upstream LLM request timed out",
            ))
        }
        Err(UpstreamError::Network(message)) => {
            state.audit.record(
                action,
                contact_id,
                run_id,
                target,
                "network_error",
                json!({"model": model, "error": message, "tools": tool_names}),
            );
            Err(gw_error(
                StatusCode::BAD_GATEWAY,
                "llm_error",
                format!("upstream LLM request failed: {message}"),
            ))
        }
    }
}

async fn llm_chat(
    State(state): State<Arc<GatewayState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let claims = match auth_sandbox(&state, &headers) {
        Ok(claims) => claims,
        Err(resp) => return resp,
    };
    let mut payload: Value = match serde_json::from_slice(&body) {
        Ok(value) => value,
        Err(_) => {
            return gw_error(StatusCode::BAD_REQUEST, "bad_request", "invalid JSON body");
        }
    };
    let Some(obj) = payload.as_object_mut() else {
        return gw_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_error",
            "request body must be a JSON object",
        );
    };
    if let Err(resp) = validate_tools(&claims, obj) {
        state.audit.record(
            "llm_chat",
            Some(claims.sub),
            Some(claims.run_id),
            state
                .config
                .llm_base_url
                .clone()
                .unwrap_or_else(|| "llm".to_string()),
            "denied",
            json!({"reason": "tool_not_allowed"}),
        );
        return resp;
    }
    let tool_names = tool_names_from_body(obj).unwrap_or_default();
    let run_key = state.get_run_key(claims.sub, claims.run_id);
    let default_model = run_key
        .as_ref()
        .map(|key| key.model.as_str())
        .unwrap_or(state.config.llm_model.as_str());
    let model = inject_model(obj, default_model);
    if model.is_empty() {
        return gw_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "llm_not_configured",
            "LLM_MODEL is not configured",
        );
    }
    clamp_max_tokens(obj, state.config.llm_max_output_tokens);
    if let Err(err) = state.quota.check_rpm(claims.sub).await {
        return gw_error(StatusCode::TOO_MANY_REQUESTS, err.code, err.message);
    }
    if let Err(err) = state.quota.check_daily_tokens(claims.sub).await {
        return gw_error(StatusCode::TOO_MANY_REQUESTS, err.code, err.message);
    }
    let (upstream, api_key, target): (Arc<dyn LlmUpstream>, String, String) = match run_key {
        Some(entry) => {
            let upstream: Arc<dyn LlmUpstream> = match ReqwestLlmUpstream::new(
                Some(entry.base_url.clone()),
                state.config.llm_timeout_ms,
            ) {
                Ok(upstream) => Arc::new(upstream),
                Err(err) => {
                    return gw_error(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "internal_error",
                        format!("invalid BYOK base URL: {err}"),
                    );
                }
            };
            (upstream, entry.api_key, entry.base_url)
        }
        None => (
            state.upstream.clone(),
            state.config.llm_api_key.clone().unwrap_or_default(),
            state
                .config
                .llm_base_url
                .clone()
                .unwrap_or_else(|| "llm-not-configured".to_string()),
        ),
    };
    match forward_llm(
        &state,
        &upstream,
        &api_key,
        "chat/completions",
        obj.clone(),
        "llm_chat",
        Some(claims.sub),
        Some(claims.run_id),
        &target,
        &tool_names,
    )
    .await
    {
        Ok(resp) => resp,
        Err(resp) => resp,
    }
}

#[derive(Debug, Deserialize)]
struct HttpFetchBody {
    url: String,
    #[serde(default)]
    method: Option<String>,
    #[serde(default)]
    headers: Option<HashMap<String, String>>,
    #[serde(default)]
    body: Option<Value>,
}

fn body_to_bytes(value: &Value) -> Vec<u8> {
    match value {
        Value::String(s) => s.as_bytes().to_vec(),
        other => other.to_string().into_bytes(),
    }
}

async fn http_fetch(
    State(state): State<Arc<GatewayState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let claims = match auth_sandbox(&state, &headers) {
        Ok(claims) => claims,
        Err(resp) => return resp,
    };
    let parsed: HttpFetchBody = match serde_json::from_slice(&body) {
        Ok(value) => value,
        Err(_) => {
            return gw_error(StatusCode::BAD_REQUEST, "bad_request", "invalid JSON body");
        }
    };
    let method_raw = parsed
        .method
        .as_deref()
        .unwrap_or("GET")
        .trim()
        .to_ascii_uppercase();
    let method = match method_raw.as_str() {
        "GET" => Method::GET,
        "POST" => Method::POST,
        "HEAD" => Method::HEAD,
        _ => {
            return gw_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                "validation_error",
                "method must be GET, POST or HEAD",
            );
        }
    };
    let url = match Url::parse(parsed.url.trim()) {
        Ok(url) => url,
        Err(_) => {
            return gw_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                "validation_error",
                "invalid url",
            );
        }
    };
    if !matches!(url.scheme(), "http" | "https") {
        return gw_error(
            StatusCode::FORBIDDEN,
            "domain_not_allowed",
            "only http/https URLs are allowed",
        );
    }
    if !url.username().is_empty() || url.password().is_some() {
        return gw_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_error",
            "credentials in URL are not allowed",
        );
    }
    let Some(host) = url.host_str().map(normalize_host) else {
        return gw_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_error",
            "url missing host",
        );
    };
    if !state.config.is_host_allowed(&host, &claims) {
        state.audit.record(
            "http_fetch",
            Some(claims.sub),
            Some(claims.run_id),
            &host,
            "denied",
            json!({"reason": "domain_not_allowed", "method": method_raw}),
        );
        return gw_error_details(
            StatusCode::FORBIDDEN,
            "domain_not_allowed",
            format!("domain `{host}` is not in the sandbox allowlist"),
            json!({"host": host}),
        );
    }
    let request_body = parsed.body.as_ref().map(body_to_bytes);
    if let Some(bytes) = &request_body {
        if bytes.len() > MAX_FETCH_BODY_BYTES {
            return gw_error(
                StatusCode::PAYLOAD_TOO_LARGE,
                "payload_too_large",
                "request body exceeds 2 MiB limit",
            );
        }
    }
    let port = url
        .port_or_known_default()
        .unwrap_or(if url.scheme() == "https" { 443 } else { 80 });
    let ips = match state.resolver.resolve(&host, port).await {
        Ok(ips) if !ips.is_empty() => ips,
        Ok(_) => {
            return gw_error(
                StatusCode::BAD_GATEWAY,
                "dns_error",
                format!("no addresses resolved for {host}"),
            );
        }
        Err(err) => {
            return gw_error(StatusCode::BAD_GATEWAY, "dns_error", err);
        }
    };
    if ips.iter().any(|ip| !state.config.is_ip_allowed(*ip)) {
        state.audit.record(
            "http_fetch",
            Some(claims.sub),
            Some(claims.run_id),
            &host,
            "denied",
            json!({"reason": "ssrf_blocked", "method": method_raw}),
        );
        return gw_error_details(
            StatusCode::FORBIDDEN,
            "ssrf_blocked",
            format!("resolved address for `{host}` is not a public IP"),
            json!({"host": host}),
        );
    }
    let addrs: Vec<SocketAddr> = ips.iter().map(|ip| SocketAddr::new(*ip, port)).collect();
    let mut forward_headers: Vec<(String, String)> = parsed
        .headers
        .unwrap_or_default()
        .into_iter()
        .map(|(k, v)| (k.to_ascii_lowercase(), v))
        .filter(|(k, _)| {
            !matches!(
                k.as_str(),
                "host"
                    | "content-length"
                    | "connection"
                    | "transfer-encoding"
                    | "proxy-authorization"
            )
        })
        .collect();
    forward_headers.push(("host".to_string(), url_authority(&url)));
    let started = Instant::now();
    let req = FetchRequest {
        url: url.clone(),
        method: method.clone(),
        headers: forward_headers,
        body: if method == Method::POST {
            request_body
        } else {
            None
        },
        timeout: Duration::from_secs(30),
        resolved: addrs,
    };
    let target = host.clone();
    match state.fetcher.fetch(req).await {
        Ok(resp) => {
            let mut body_bytes = resp.body;
            let mut truncated = resp.truncated;
            if body_bytes.len() > MAX_FETCH_BODY_BYTES {
                body_bytes.truncate(MAX_FETCH_BODY_BYTES);
                truncated = true;
            }
            let body_text = String::from_utf8_lossy(&body_bytes).to_string();
            let header_map: Map<String, Value> = resp
                .headers
                .iter()
                .map(|(k, v)| (k.clone(), Value::String(v.clone())))
                .collect();
            let duration_ms = if resp.duration_ms > 0 {
                resp.duration_ms
            } else {
                started.elapsed().as_millis() as u64
            };
            state.audit.record(
                "http_fetch",
                Some(claims.sub),
                Some(claims.run_id),
                &target,
                "ok",
                json!({
                    "method": method_raw,
                    "status": resp.status,
                    "bytes": body_bytes.len(),
                    "truncated": truncated,
                    "duration_ms": duration_ms,
                }),
            );
            (
                StatusCode::OK,
                Json(json!({
                    "status": resp.status,
                    "headers": header_map,
                    "body": body_text,
                    "truncated": truncated,
                    "duration_ms": duration_ms,
                })),
            )
                .into_response()
        }
        Err(err) => {
            state.audit.record(
                "http_fetch",
                Some(claims.sub),
                Some(claims.run_id),
                &target,
                "error",
                json!({"method": method_raw, "error": err}),
            );
            gw_error(
                StatusCode::BAD_GATEWAY,
                "fetch_error",
                format!("fetch failed: {err}"),
            )
        }
    }
}

#[derive(Debug, Deserialize)]
struct RunKeyBody {
    contact_id: Uuid,
    run_id: Uuid,
    base_url: String,
    model: String,
    api_key: String,
}

/// Registers per-run creator BYOK credentials from the worker (internal
/// channel only: `X-Internal-Token` + `X-Service`). The key stays in gateway
/// memory with a short TTL and is used only for the matching contact+run
/// `SANDBOX_TOKEN`; it is never logged or returned.
async fn register_run_key(
    State(state): State<Arc<GatewayState>>,
    headers: HeaderMap,
    Json(body): Json<RunKeyBody>,
) -> Response {
    if let Err(resp) = auth_internal(&state, &headers) {
        return resp;
    }
    if body.contact_id.is_nil() || body.run_id.is_nil() {
        return gw_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_error",
            "contact_id and run_id are required",
        );
    }
    let base_url = body.base_url.trim().trim_end_matches('/').to_string();
    match Url::parse(&base_url) {
        Ok(url) if matches!(url.scheme(), "http" | "https") && url.host_str().is_some() => {}
        _ => {
            return gw_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                "validation_error",
                "base_url must be an http(s) URL",
            );
        }
    }
    let model = body.model.trim().to_string();
    if model.is_empty() || model.len() > 200 {
        return gw_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_error",
            "model is required",
        );
    }
    let api_key = body.api_key.trim().to_string();
    if api_key.is_empty() || api_key.chars().count() > 512 || api_key.contains(['\r', '\n']) {
        return gw_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_error",
            "api_key is invalid",
        );
    }
    let host = Url::parse(&base_url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_default();
    state.put_run_key(
        body.run_id,
        RunKeyEntry {
            contact_id: body.contact_id,
            base_url,
            model,
            api_key,
            expires_at: Instant::now() + Duration::from_secs(RUN_KEY_TTL_SECS),
        },
    );
    state.audit.record(
        "run_key_register",
        Some(body.contact_id),
        Some(body.run_id),
        &host,
        "ok",
        json!({"model": body.model}),
    );
    (StatusCode::OK, Json(json!({"ok": true}))).into_response()
}

#[derive(Debug, Deserialize)]
struct ToolExecBody {
    tool: String,
    #[serde(default)]
    args: Value,
}

/// Host-side workspace tool execution for sandbox CLIs: verifies the
/// short-lived `SANDBOX_TOKEN`, enforces `allow_tools` and the token's tool
/// whitelist (double enforcement with the worker), then forwards to the
/// worker's internal tool endpoint with the verified contact/run identity.
async fn tool_exec(
    State(state): State<Arc<GatewayState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let claims = match auth_sandbox(&state, &headers) {
        Ok(claims) => claims,
        Err(resp) => return resp,
    };
    let parsed: ToolExecBody = match serde_json::from_slice(&body) {
        Ok(value) => value,
        Err(_) => {
            return gw_error(StatusCode::BAD_REQUEST, "bad_request", "invalid JSON body");
        }
    };
    let tool = parsed.tool.trim().to_string();
    if tool.is_empty() {
        return gw_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_error",
            "tool name is required",
        );
    }
    if !claims.allow_tools {
        state.audit.record(
            "tool_exec",
            Some(claims.sub),
            Some(claims.run_id),
            &tool,
            "denied",
            json!({"reason": "tool_not_allowed"}),
        );
        return gw_error(
            StatusCode::FORBIDDEN,
            "tool_not_allowed",
            "tools are disabled for this run (allow_tools=false)",
        );
    }
    let allowed: HashSet<&str> = claims.tools.iter().map(|t| t.as_str()).collect();
    if !allowed.contains(tool.as_str()) {
        state.audit.record(
            "tool_exec",
            Some(claims.sub),
            Some(claims.run_id),
            &tool,
            "denied",
            json!({"reason": "tool_not_allowed"}),
        );
        return gw_error_details(
            StatusCode::FORBIDDEN,
            "tool_not_allowed",
            format!("tool `{tool}` is not allowed for this run"),
            json!({"tool": tool}),
        );
    }
    if !crate::services::workspace::WORKSPACE_TOOL_NAMES.contains(&tool.as_str()) {
        return gw_error_details(
            StatusCode::FORBIDDEN,
            "tool_not_allowed",
            format!("tool `{tool}` is not handled by the workspace tool endpoint"),
            json!({"tool": tool}),
        );
    }
    let args = if parsed.args.is_null() {
        json!({})
    } else {
        parsed.args
    };
    let request = ToolExecRequest {
        contact_id: claims.sub,
        run_id: claims.run_id,
        tool: tool.clone(),
        args,
    };
    match state.tools.execute(request).await {
        Ok(value) => {
            let ok = value.get("ok").and_then(Value::as_bool).unwrap_or(false);
            state.audit.record(
                "tool_exec",
                Some(claims.sub),
                Some(claims.run_id),
                &tool,
                if ok { "ok" } else { "tool_error" },
                json!({"ok": ok}),
            );
            (StatusCode::OK, Json(value)).into_response()
        }
        Err(message) => {
            state.audit.record(
                "tool_exec",
                Some(claims.sub),
                Some(claims.run_id),
                &tool,
                "backend_error",
                json!({"error": message}),
            );
            gw_error(StatusCode::BAD_GATEWAY, "tool_execution_failed", message)
        }
    }
}

fn url_authority(url: &Url) -> String {
    match url.port() {
        Some(port) => format!("{}:{port}", url.host_str().unwrap_or_default()),
        None => url.host_str().unwrap_or_default().to_string(),
    }
}

async fn internal_complete(
    State(state): State<Arc<GatewayState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let service = match auth_internal(&state, &headers) {
        Ok(service) => service,
        Err(resp) => return resp,
    };
    let mut payload: Value = match serde_json::from_slice(&body) {
        Ok(value) => value,
        Err(_) => {
            return gw_error(StatusCode::BAD_REQUEST, "bad_request", "invalid JSON body");
        }
    };
    let Some(obj) = payload.as_object_mut() else {
        return gw_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_error",
            "request body must be a JSON object",
        );
    };
    if obj.get("tools").map(|t| !t.is_null()).unwrap_or(false) {
        return gw_error(
            StatusCode::FORBIDDEN,
            "tool_not_allowed",
            "internal completions do not accept tools",
        );
    }
    let model = inject_model(obj, &state.config.llm_model);
    if model.is_empty() {
        return gw_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "llm_not_configured",
            "LLM_MODEL is not configured",
        );
    }
    clamp_max_tokens(obj, state.config.llm_max_output_tokens);
    let target = state
        .config
        .llm_base_url
        .clone()
        .unwrap_or_else(|| "llm-not-configured".to_string());
    let action = format!("llm_complete_internal:{service}");
    match forward_llm(
        &state,
        &state.upstream,
        state.config.llm_api_key.as_deref().unwrap_or(""),
        "chat/completions",
        obj.clone(),
        &action,
        None,
        None,
        &target,
        &[],
    )
    .await
    {
        Ok(resp) => resp,
        Err(resp) => resp,
    }
}

async fn internal_embed(
    State(state): State<Arc<GatewayState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let service = match auth_internal(&state, &headers) {
        Ok(service) => service,
        Err(resp) => return resp,
    };
    let mut payload: Value = match serde_json::from_slice(&body) {
        Ok(value) => value,
        Err(_) => {
            return gw_error(StatusCode::BAD_REQUEST, "bad_request", "invalid JSON body");
        }
    };
    let Some(obj) = payload.as_object_mut() else {
        return gw_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_error",
            "request body must be a JSON object",
        );
    };
    let model = inject_model(obj, &state.config.llm_embedding_model);
    if model.is_empty() {
        return gw_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "llm_not_configured",
            "LLM_EMBEDDING_MODEL is not configured",
        );
    }
    let target = state
        .config
        .llm_base_url
        .clone()
        .unwrap_or_else(|| "llm-not-configured".to_string());
    let action = format!("llm_embed_internal:{service}");
    match forward_llm(
        &state,
        &state.upstream,
        state.config.llm_api_key.as_deref().unwrap_or(""),
        "embeddings",
        obj.clone(),
        &action,
        None,
        None,
        &target,
        &[],
    )
    .await
    {
        Ok(resp) => resp,
        Err(resp) => resp,
    }
}

/// Extracts the sandbox token from a `Proxy-Authorization` header value
/// (`Bearer <jwt>` or `Basic base64("<jwt>:")`).
pub fn parse_proxy_token(header_value: &str) -> Option<String> {
    let value = header_value.trim();
    if let Some(rest) = value
        .strip_prefix("Bearer ")
        .or_else(|| value.strip_prefix("bearer "))
    {
        let token = rest.trim();
        return (!token.is_empty()).then(|| token.to_string());
    }
    if let Some(rest) = value
        .strip_prefix("Basic ")
        .or_else(|| value.strip_prefix("basic "))
    {
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(rest.trim())
            .ok()?;
        let text = String::from_utf8(decoded).ok()?;
        let username = text.split(':').next().unwrap_or_default().trim();
        return (!username.is_empty()).then(|| username.to_string());
    }
    None
}

/// Runs the gateway HTTP server + forward proxy until shutdown.
pub async fn run_from_env() -> anyhow::Result<()> {
    let config = GatewayConfig::from_env()?;
    let listen = config.listen_addr.clone();
    let proxy_listen = config.proxy_listen_addr.clone();
    let state = GatewayState::new(config)?;

    let proxy_listener = tokio::net::TcpListener::bind(&proxy_listen)
        .await
        .map_err(|e| anyhow::anyhow!("failed to bind proxy {proxy_listen}: {e}"))?;
    let proxy_state = state.clone();
    tokio::spawn(async move {
        if let Err(err) = proxy::serve_proxy(proxy_listener, proxy_state).await {
            tracing::error!(error = %err, "sandbox-gateway proxy server exited");
        }
    });

    let router = build_router(state);
    let listener = tokio::net::TcpListener::bind(&listen)
        .await
        .map_err(|e| anyhow::anyhow!("failed to bind {listen}: {e}"))?;
    tracing::info!(addr = %listen, proxy = %proxy_listen, "sandbox-gateway listening");
    axum::serve(listener, router)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .map_err(|e| anyhow::anyhow!("sandbox-gateway server error: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::sandbox_token::SandboxJwtService;
    use std::sync::Mutex as StdMutex;

    #[derive(Default)]
    struct StubUpstream {
        calls: StdMutex<Vec<(String, Value, String)>>,
        response: StdMutex<Option<Result<(u16, Value), UpstreamError>>>,
    }

    impl StubUpstream {
        fn returning(status: u16, body: Value) -> Arc<Self> {
            let stub = Arc::new(Self::default());
            *stub.response.lock().unwrap() = Some(Ok((status, body)));
            stub
        }
        fn failing(err: UpstreamError) -> Arc<Self> {
            let stub = Arc::new(Self::default());
            *stub.response.lock().unwrap() = Some(Err(err));
            stub
        }
        fn calls(&self) -> Vec<(String, Value, String)> {
            self.calls.lock().unwrap().clone()
        }
    }

    #[async_trait]
    impl LlmUpstream for StubUpstream {
        async fn request(
            &self,
            endpoint: &str,
            body: Value,
            api_key: &str,
        ) -> Result<UpstreamResponse, UpstreamError> {
            self.calls
                .lock()
                .unwrap()
                .push((endpoint.to_string(), body, api_key.to_string()));
            let configured = self.response.lock().unwrap().clone();
            match configured {
                Some(Ok((status, json_body))) => Ok(UpstreamResponse {
                    status,
                    content_type: Some("application/json".into()),
                    body: UpstreamBody::Full(Bytes::from(json_body.to_string())),
                }),
                Some(Err(err)) => Err(err),
                None => Ok(UpstreamResponse {
                    status: 200,
                    content_type: Some("application/json".into()),
                    body: UpstreamBody::Full(Bytes::from(
                        json!({"choices": [], "usage": {"prompt_tokens": 1, "completion_tokens": 1}})
                            .to_string(),
                    )),
                }),
            }
        }
    }

    struct StubResolver {
        ips: Vec<IpAddr>,
    }

    #[async_trait]
    impl HostResolver for StubResolver {
        async fn resolve(&self, _host: &str, _port: u16) -> Result<Vec<IpAddr>, String> {
            Ok(self.ips.clone())
        }
    }

    struct StubFetcher {
        calls: StdMutex<Vec<FetchRequest>>,
        body: Vec<u8>,
        status: u16,
    }

    impl StubFetcher {
        fn new(status: u16, body: &str) -> Arc<Self> {
            Arc::new(Self {
                calls: StdMutex::new(Vec::new()),
                body: body.as_bytes().to_vec(),
                status,
            })
        }
    }

    #[async_trait]
    impl HttpFetcher for StubFetcher {
        async fn fetch(&self, req: FetchRequest) -> Result<FetchResponse, String> {
            self.calls.lock().unwrap().push(req);
            Ok(FetchResponse {
                status: self.status,
                headers: vec![("content-type".into(), "text/plain".into())],
                body: self.body.clone(),
                truncated: false,
                duration_ms: 7,
            })
        }
    }

    fn test_state(
        config: GatewayConfig,
        upstream: Arc<dyn LlmUpstream>,
        fetcher: Arc<dyn HttpFetcher>,
        resolver: Arc<dyn HostResolver>,
    ) -> Arc<GatewayState> {
        let quota = Arc::new(MemoryQuotaTracker::new(
            config.llm_rpm_per_contact,
            config.llm_daily_tokens_per_contact,
        ));
        GatewayState::with_parts(config, fetcher, resolver, upstream, quota).unwrap()
    }

    fn default_state(upstream: Arc<dyn LlmUpstream>) -> Arc<GatewayState> {
        let config = GatewayConfig::for_tests();
        test_state(
            config,
            upstream,
            StubFetcher::new(200, "fetched"),
            Arc::new(StubResolver {
                ips: vec![IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))],
            }),
        )
    }

    fn token_for(
        state: &GatewayState,
        allow_tools: bool,
        tools: Vec<&str>,
        net_allow: Vec<&str>,
    ) -> String {
        let jwt = SandboxJwtService::new(&state.config.sandbox_jwt_secret, 900);
        let (token, _) = jwt
            .issue(
                Uuid::new_v4(),
                Uuid::new_v4(),
                allow_tools,
                tools.into_iter().map(str::to_string).collect(),
                net_allow.into_iter().map(str::to_string).collect(),
                Utc::now(),
            )
            .unwrap();
        token
    }

    async fn send(
        router: &Router,
        method: Method,
        uri: &str,
        headers: Vec<(HeaderName, String)>,
        body: Value,
    ) -> (StatusCode, Value) {
        use http_body_util::BodyExt;
        use tower::ServiceExt;
        let mut builder = axum::http::Request::builder()
            .method(method)
            .uri(uri)
            .header(CONTENT_TYPE, "application/json");
        for (name, value) in headers {
            builder = builder.header(name, value);
        }
        let req = builder.body(Body::from(body.to_string())).expect("request");
        let resp = router.clone().oneshot(req).await.expect("response");
        let status = resp.status();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let json: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, json)
    }

    fn auth_header(token: &str) -> Vec<(HeaderName, String)> {
        vec![(AUTHORIZATION, format!("Bearer {token}"))]
    }

    #[tokio::test]
    async fn healthz_is_public() {
        let state = default_state(StubUpstream::returning(200, json!({})));
        let router = build_router(state);
        let (status, body) = send(
            &router,
            Method::GET,
            "/internal/sandbox/v1/healthz",
            vec![],
            Value::Null,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["status"], "ok");
    }

    #[tokio::test]
    async fn llm_chat_requires_valid_sandbox_token() {
        let state = default_state(StubUpstream::returning(200, json!({})));
        let router = build_router(state);
        let (status, body) = send(
            &router,
            Method::POST,
            "/internal/sandbox/v1/llm/chat",
            vec![],
            json!({"messages": []}),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"]["code"], "invalid_token");

        let bad = auth_header("not-a-jwt");
        let (status, body) = send(
            &router,
            Method::POST,
            "/internal/sandbox/v1/llm/chat",
            bad,
            json!({"messages": []}),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"]["code"], "invalid_token");
    }

    #[tokio::test]
    async fn allow_tools_false_rejects_tools_and_injects_model_and_key() {
        let upstream = StubUpstream::returning(
            200,
            json!({"choices": [{"message": {"content": "hi"}}], "usage": {"prompt_tokens": 4, "completion_tokens": 2}}),
        );
        let state = default_state(upstream.clone());
        let router = build_router(state.clone());
        let token = token_for(&state, false, vec!["memory_search", "reply"], vec![]);

        // tools present while allow_tools=false -> 403 tool_not_allowed
        let (status, body) = send(
            &router,
            Method::POST,
            "/internal/sandbox/v1/llm/chat",
            auth_header(&token),
            json!({"model": "provider-default", "messages": [], "tools": [{"type": "function", "function": {"name": "bash"}}]}),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["error"]["code"], "tool_not_allowed");
        assert!(
            upstream.calls().is_empty(),
            "rejected request must not reach upstream"
        );

        // no tools -> forwarded with provider key + configured model
        let (status, body) = send(
            &router,
            Method::POST,
            "/internal/sandbox/v1/llm/chat",
            auth_header(&token),
            json!({"model": "provider-default", "messages": [{"role": "user", "content": "hi"}]}),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["choices"][0]["message"]["content"], "hi");
        let calls = upstream.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "chat/completions");
        assert_eq!(calls[0].1["model"], "test-model");
        assert_eq!(calls[0].2, "sk-test-provider-key");
        let audit = state.audit.entries();
        let ok = audit
            .iter()
            .find(|e| e.action == "llm_chat" && e.outcome == "ok")
            .unwrap();
        assert_eq!(ok.detail["prompt_tokens"], 4);
        assert_eq!(ok.detail["completion_tokens"], 2);
    }

    #[tokio::test]
    async fn allow_tools_true_filters_tool_allowlist() {
        let upstream = StubUpstream::returning(200, json!({"choices": [], "usage": {}}));
        let state = default_state(upstream.clone());
        let router = build_router(state.clone());
        let token = token_for(&state, true, vec!["bash", "reply"], vec![]);

        let (status, body) = send(
            &router,
            Method::POST,
            "/internal/sandbox/v1/llm/chat",
            auth_header(&token),
            json!({"messages": [], "tools": [{"type": "function", "function": {"name": "http_fetch"}}]}),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["error"]["code"], "tool_not_allowed");
        assert_eq!(body["error"]["details"]["tool"], "http_fetch");

        let (status, _) = send(
            &router,
            Method::POST,
            "/internal/sandbox/v1/llm/chat",
            auth_header(&token),
            json!({"messages": [], "tools": [{"type": "function", "function": {"name": "bash"}}]}),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(upstream.calls().len(), 1);
    }

    #[tokio::test]
    async fn upstream_errors_map_to_contract_codes_and_rate_limit_applies() {
        let state = default_state(StubUpstream::failing(UpstreamError::Timeout));
        let router = build_router(state.clone());
        let token = token_for(&state, false, vec!["memory_search", "reply"], vec![]);
        let (status, body) = send(
            &router,
            Method::POST,
            "/internal/sandbox/v1/llm/chat",
            auth_header(&token),
            json!({"messages": []}),
        )
        .await;
        assert_eq!(status, StatusCode::GATEWAY_TIMEOUT);
        assert_eq!(body["error"]["code"], "llm_timeout");

        // 429 upstream -> llm_rate_limited
        let state = default_state(StubUpstream::returning(429, json!({"error": "slow down"})));
        let router = build_router(state.clone());
        let token = token_for(&state, false, vec!["memory_search", "reply"], vec![]);
        let (status, body) = send(
            &router,
            Method::POST,
            "/internal/sandbox/v1/llm/chat",
            auth_header(&token),
            json!({"messages": []}),
        )
        .await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(body["error"]["code"], "llm_rate_limited");

        // per-contact rpm quota -> 429 quota_exceeded
        let mut config = GatewayConfig::for_tests();
        config.llm_rpm_per_contact = 1;
        let state = test_state(
            config,
            StubUpstream::returning(200, json!({"choices": [], "usage": {}})),
            StubFetcher::new(200, "ok"),
            Arc::new(StubResolver {
                ips: vec![IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))],
            }),
        );
        let router = build_router(state.clone());
        let token = token_for(&state, false, vec![], vec![]);
        let (status, _) = send(
            &router,
            Method::POST,
            "/internal/sandbox/v1/llm/chat",
            auth_header(&token),
            json!({"messages": []}),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let (status, body) = send(
            &router,
            Method::POST,
            "/internal/sandbox/v1/llm/chat",
            auth_header(&token),
            json!({"messages": []}),
        )
        .await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(body["error"]["code"], "quota_exceeded");
    }

    #[tokio::test]
    async fn llm_not_configured_is_explicit_503() {
        let mut config = GatewayConfig::for_tests();
        config.llm_base_url = None;
        config.llm_model = String::new();
        let state = test_state(
            config,
            Arc::new(NotConfiguredUpstream),
            StubFetcher::new(200, "ok"),
            Arc::new(StubResolver { ips: vec![] }),
        );
        let router = build_router(state.clone());
        let token = token_for(&state, false, vec![], vec![]);
        let (status, body) = send(
            &router,
            Method::POST,
            "/internal/sandbox/v1/llm/chat",
            auth_header(&token),
            json!({"messages": []}),
        )
        .await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body["error"]["code"], "llm_not_configured");

        // upstream not configured but model present
        let mut config = GatewayConfig::for_tests();
        config.llm_base_url = None;
        let state = test_state(
            config,
            Arc::new(NotConfiguredUpstream),
            StubFetcher::new(200, "ok"),
            Arc::new(StubResolver { ips: vec![] }),
        );
        let router = build_router(state.clone());
        let token = token_for(&state, false, vec![], vec![]);
        let (status, body) = send(
            &router,
            Method::POST,
            "/internal/sandbox/v1/llm/chat",
            auth_header(&token),
            json!({"messages": []}),
        )
        .await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body["error"]["code"], "llm_not_configured");
    }

    #[tokio::test]
    async fn http_fetch_enforces_allowlist_ssrf_and_forwards_allowed_requests() {
        let fetcher = StubFetcher::new(200, "hello from upstream");
        let state = test_state(
            GatewayConfig::for_tests(),
            StubUpstream::returning(200, json!({})),
            fetcher.clone(),
            Arc::new(StubResolver {
                ips: vec![IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))],
            }),
        );
        let router = build_router(state.clone());
        let token = token_for(&state, true, vec![], vec!["api.percontact.example"]);

        // disallowed domain
        let (status, body) = send(
            &router,
            Method::POST,
            "/internal/sandbox/v1/http/fetch",
            auth_header(&token),
            json!({"url": "https://evil.example/secret"}),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["error"]["code"], "domain_not_allowed");

        // method validation + per-contact allowlist
        let (status, body) = send(
            &router,
            Method::POST,
            "/internal/sandbox/v1/http/fetch",
            auth_header(&token),
            json!({"url": "https://api.percontact.example/v1/items", "method": "DELETE"}),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "validation_error");

        let (status, body) = send(
            &router,
            Method::POST,
            "/internal/sandbox/v1/http/fetch",
            auth_header(&token),
            json!({"url": "https://api.percontact.example/v1/items?x=1", "method": "GET", "headers": {"X-Test": "1"}}),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["status"], 200);
        assert_eq!(body["body"], "hello from upstream");
        let calls = fetcher.calls.lock().unwrap().clone();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].url.host_str(), Some("api.percontact.example"));
        assert!(calls[0]
            .headers
            .iter()
            .any(|(k, v)| k == "x-test" && v == "1"));
        assert_eq!(
            calls[0].resolved[0].ip(),
            IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))
        );

        // SSRF: allowed host resolving to loopback is blocked
        let state = test_state(
            GatewayConfig::for_tests(),
            StubUpstream::returning(200, json!({})),
            StubFetcher::new(200, "should not happen"),
            Arc::new(StubResolver {
                ips: vec![IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1))],
            }),
        );
        let router = build_router(state.clone());
        let token = token_for(&state, true, vec![], vec![]);
        let (status, body) = send(
            &router,
            Method::POST,
            "/internal/sandbox/v1/http/fetch",
            auth_header(&token),
            json!({"url": "https://api.example.com/"}),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["error"]["code"], "ssrf_blocked");

        // private IP literals are rejected by the guard itself
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "::1",
            "fe80::1",
            "fc00::1",
        ] {
            assert!(
                is_forbidden_ip(ip.parse().unwrap()),
                "{ip} must be forbidden"
            );
        }
        assert!(!is_forbidden_ip("93.184.216.34".parse().unwrap()));
        assert!(!is_forbidden_ip(
            "2606:2800:220:1:248:1893:25c8:1946".parse().unwrap()
        ));
    }

    #[tokio::test]
    async fn internal_complete_requires_internal_token_and_service() {
        let upstream =
            StubUpstream::returning(200, json!({"choices": [{"message": {"content": "[]"}}]}));
        let state = default_state(upstream.clone());
        let router = build_router(state.clone());
        let (status, body) = send(
            &router,
            Method::POST,
            "/internal/llm/complete",
            vec![(HeaderName::from_static("x-service"), "worker".into())],
            json!({"messages": []}),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"]["code"], "invalid_internal_token");

        let headers = vec![
            (
                HeaderName::from_static("x-internal-token"),
                "test-internal-token".into(),
            ),
            (HeaderName::from_static("x-service"), "worker".into()),
        ];
        let (status, body) = send(
            &router,
            Method::POST,
            "/internal/llm/complete",
            headers.clone(),
            json!({"messages": [{"role": "user", "content": "extract"}]}),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["choices"][0]["message"]["content"], "[]");
        assert_eq!(upstream.calls()[0].1["model"], "test-model");

        // tools rejected on internal endpoint
        let (status, body) = send(
            &router,
            Method::POST,
            "/internal/llm/complete",
            headers,
            json!({"messages": [], "tools": [{"type": "function", "function": {"name": "bash"}}]}),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["error"]["code"], "tool_not_allowed");
    }

    #[tokio::test]
    async fn real_http_upstream_injects_provider_key_and_maps_timeout() {
        use std::sync::Mutex as StdMutex;

        #[derive(Clone)]
        struct StubCtx {
            captured: Arc<StdMutex<Vec<(String, Value)>>>,
            delay_ms: u64,
        }

        async fn chat_handler(
            axum::extract::State(ctx): axum::extract::State<StubCtx>,
            headers: HeaderMap,
            Json(body): Json<Value>,
        ) -> Json<Value> {
            let auth = headers
                .get(AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .to_string();
            ctx.captured.lock().unwrap().push((auth, body));
            if ctx.delay_ms > 0 {
                tokio::time::sleep(Duration::from_millis(ctx.delay_ms)).await;
            }
            Json(json!({
                "choices": [{"message": {"content": "real upstream"}}],
                "usage": {"prompt_tokens": 3, "completion_tokens": 1}
            }))
        }

        let captured = Arc::new(StdMutex::new(Vec::new()));
        let app = Router::new()
            .route("/v1/chat/completions", post(chat_handler))
            .with_state(StubCtx {
                captured: captured.clone(),
                delay_ms: 0,
            });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let mut config = GatewayConfig::for_tests();
        config.llm_base_url = Some(format!("http://{addr}/v1"));
        let state = GatewayState::new(config).unwrap();
        let router = build_router(state.clone());
        let token = token_for(&state, false, vec!["memory_search", "reply"], vec![]);
        let (status, body) = send(
            &router,
            Method::POST,
            "/internal/sandbox/v1/llm/chat",
            auth_header(&token),
            json!({"model": "provider-default", "messages": [{"role": "user", "content": "hi"}]}),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{}", body);
        assert_eq!(body["choices"][0]["message"]["content"], "real upstream");
        let calls = captured.lock().unwrap().clone();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "Bearer sk-test-provider-key");
        assert_eq!(calls[0].1["model"], "test-model");
        assert_eq!(calls[0].1["max_tokens"], 1024);
        let audit = state.audit.entries();
        assert!(audit.iter().any(|e| e.action == "llm_chat"
            && e.outcome == "ok"
            && e.detail["prompt_tokens"] == 3));

        // Upstream timeout -> 504 llm_timeout.
        #[derive(Clone)]
        struct SlowCtx;
        async fn slow_handler() -> Json<Value> {
            tokio::time::sleep(Duration::from_millis(500)).await;
            Json(json!({"choices": []}))
        }
        let slow_app = Router::new()
            .route("/v1/chat/completions", post(slow_handler))
            .with_state(SlowCtx);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let slow_addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, slow_app).await;
        });
        let mut config = GatewayConfig::for_tests();
        config.llm_base_url = Some(format!("http://{slow_addr}/v1"));
        config.llm_timeout_ms = 100;
        let state = GatewayState::new(config).unwrap();
        let router = build_router(state.clone());
        let token = token_for(&state, false, vec![], vec![]);
        let started = Instant::now();
        let (status, body) = send(
            &router,
            Method::POST,
            "/internal/sandbox/v1/llm/chat",
            auth_header(&token),
            json!({"messages": [{"role": "user", "content": "slow"}]}),
        )
        .await;
        assert_eq!(status, StatusCode::GATEWAY_TIMEOUT, "{}", body);
        assert_eq!(body["error"]["code"], "llm_timeout");
        assert!(started.elapsed() < Duration::from_millis(450));
    }

    #[tokio::test]
    async fn run_key_registration_requires_internal_token_and_binds_contact_run() {
        let state = default_state(StubUpstream::returning(200, json!({})));
        let router = build_router(state.clone());
        let contact = Uuid::new_v4();
        let run = Uuid::new_v4();
        let body = json!({
            "contact_id": contact,
            "run_id": run,
            "base_url": "https://api.example.com/v1",
            "model": "byok-model",
            "api_key": "byok-secret-123"
        });
        let (status, _) = send(
            &router,
            Method::POST,
            "/internal/sandbox/v1/run-key",
            vec![],
            body.clone(),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let headers = vec![
            (
                HeaderName::from_static("x-internal-token"),
                "test-internal-token".to_string(),
            ),
            (HeaderName::from_static("x-service"), "worker".to_string()),
        ];
        let (status, resp) = send(
            &router,
            Method::POST,
            "/internal/sandbox/v1/run-key",
            headers,
            body,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{resp}");
        let entry = state.get_run_key(contact, run).expect("run key stored");
        assert_eq!(entry.base_url, "https://api.example.com/v1");
        assert_eq!(entry.model, "byok-model");
        assert_eq!(entry.api_key, "byok-secret-123");
        assert!(state.get_run_key(Uuid::new_v4(), run).is_none());
        let audit = serde_json::to_string(&state.audit.entries()).unwrap();
        assert!(
            !audit.contains("byok-secret-123"),
            "audit leaked key: {audit}"
        );
    }

    #[test]
    fn host_allowlist_and_proxy_token_parsing() {
        let config = GatewayConfig::for_tests();
        let jwt = SandboxJwtService::new(&config.sandbox_jwt_secret, 900);
        let (token, _) = jwt
            .issue(
                Uuid::new_v4(),
                Uuid::new_v4(),
                true,
                vec![],
                vec!["extra.example".into()],
                Utc::now(),
            )
            .unwrap();
        let claims = jwt.verify(&token).unwrap();
        assert!(config.is_host_allowed("api.example.com", &claims));
        assert!(config.is_host_allowed("API.EXAMPLE.COM.", &claims));
        assert!(
            config.is_host_allowed("llm.stub", &claims),
            "LLM host always allowed"
        );
        assert!(config.is_host_allowed("extra.example", &claims));
        assert!(!config.is_host_allowed("evil.example", &claims));
        assert!(!config.is_host_allowed("sub.api.example.com", &claims));
        assert!(host_matches("a.b.example.com", "*.b.example.com"));
        assert!(!host_matches("b.example.com", "*.b.example.com"));
        assert_eq!(
            parse_proxy_token(&format!("Bearer {token}")),
            Some(token.clone())
        );
        let basic = base64::engine::general_purpose::STANDARD.encode(format!("{token}:"));
        assert_eq!(
            parse_proxy_token(&format!("Basic {basic}")),
            Some(token.clone())
        );
        assert_eq!(parse_proxy_token("Basic !!!"), None);
        assert_eq!(parse_proxy_token("Digest foo"), None);
        assert!(config.is_ip_allowed("93.184.216.34".parse().unwrap()));
        assert!(!config.is_ip_allowed("127.0.0.1".parse().unwrap()));
    }

    #[derive(Default)]
    struct RecordingTools {
        calls: Mutex<Vec<ToolExecRequest>>,
        response: Value,
    }

    #[async_trait]
    impl ToolDispatcher for RecordingTools {
        async fn execute(&self, request: ToolExecRequest) -> Result<Value, String> {
            self.calls.lock().unwrap().push(request);
            Ok(self.response.clone())
        }
    }

    fn state_with_tools(tools: Arc<RecordingTools>) -> Arc<GatewayState> {
        let config = GatewayConfig::for_tests();
        let quota = Arc::new(MemoryQuotaTracker::new(
            config.llm_rpm_per_contact,
            config.llm_daily_tokens_per_contact,
        ));
        GatewayState::with_parts_and_tools(
            config,
            StubFetcher::new(200, "fetched"),
            Arc::new(StubResolver { ips: vec![] }),
            StubUpstream::returning(200, json!({})),
            quota,
            tools,
        )
        .unwrap()
    }

    #[tokio::test]
    async fn tools_exec_enforces_allowlist_token_and_forwards_verified_identity() {
        let tools = Arc::new(RecordingTools {
            calls: Mutex::new(Vec::new()),
            response: json!({"ok": true, "output": {"path": "a.txt", "content": "hi"}}),
        });
        let state = state_with_tools(tools.clone());
        let router = build_router(state.clone());
        let jwt = SandboxJwtService::new(&state.config.sandbox_jwt_secret, 900);
        let contact_id = Uuid::new_v4();
        let run_id = Uuid::new_v4();

        // Missing token -> 401.
        let (status, body) = send(
            &router,
            Method::POST,
            "/internal/sandbox/v1/tools/exec",
            vec![],
            json!({"tool": "workspace_read", "args": {"path": "a.txt"}}),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"]["code"], "invalid_token");

        // allow_tools=false -> 403 tool_not_allowed, dispatcher untouched.
        let (token_off, _) = jwt
            .issue(
                contact_id,
                run_id,
                false,
                vec!["memory_search".into(), "reply".into()],
                vec![],
                Utc::now(),
            )
            .unwrap();
        let (status, body) = send(
            &router,
            Method::POST,
            "/internal/sandbox/v1/tools/exec",
            auth_header(&token_off),
            json!({"tool": "workspace_read", "args": {"path": "a.txt"}}),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["error"]["code"], "tool_not_allowed");
        assert!(tools.calls.lock().unwrap().is_empty());

        // allow_tools=true with only workspace_read in claims.
        let (token_on, _) = jwt
            .issue(
                contact_id,
                run_id,
                true,
                vec!["workspace_read".into(), "workspace_list".into()],
                vec![],
                Utc::now(),
            )
            .unwrap();
        // Tool outside claims whitelist -> 403.
        let (status, body) = send(
            &router,
            Method::POST,
            "/internal/sandbox/v1/tools/exec",
            auth_header(&token_on),
            json!({"tool": "workspace_write", "args": {"path": "b", "content": "x"}}),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["error"]["code"], "tool_not_allowed");
        assert_eq!(body["error"]["details"]["tool"], "workspace_write");
        // Non-workspace tool on this endpoint -> 403.
        let (status, body) = send(
            &router,
            Method::POST,
            "/internal/sandbox/v1/tools/exec",
            auth_header(&token_on),
            json!({"tool": "bash", "args": {"command": "id"}}),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["error"]["code"], "tool_not_allowed");
        assert!(tools.calls.lock().unwrap().is_empty());

        // Allowed call: identity comes from the token, not the body.
        let (status, body) = send(
            &router,
            Method::POST,
            "/internal/sandbox/v1/tools/exec",
            auth_header(&token_on),
            json!({
                "tool": "workspace_read",
                "args": {"path": "a.txt"},
                "contact_id": Uuid::new_v4(),
                "run_id": Uuid::new_v4()
            }),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["ok"], true);
        assert_eq!(body["output"]["content"], "hi");
        let calls = tools.calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].contact_id, contact_id);
        assert_eq!(calls[0].run_id, run_id);
        assert_eq!(calls[0].tool, "workspace_read");
        assert_eq!(calls[0].args, json!({"path": "a.txt"}));
        assert!(state
            .audit
            .entries()
            .iter()
            .any(|e| e.action == "tool_exec" && e.outcome == "ok"));
    }
}
