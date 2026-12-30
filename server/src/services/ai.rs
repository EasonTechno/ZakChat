//! User-level BYOK AI service: encrypted API key storage (AES-256-GCM),
//! provider presets (OpenAI-compatible + Anthropic Messages), unified
//! `LlmClient`, smart suggestions, and the host-side BYOK reply engine.
//!
//! Secrets never leave the process: plaintext keys are only held in memory for
//! the duration of an outbound provider call, are never logged, never returned
//! by any API, and never placed in sandbox/Pi containers.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use base64::Engine as _;
use chrono::{DateTime, Datelike, Utc};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::config::Config;
use crate::error::{AppError, AppResult};
use crate::models::ai::{
    AiConfigTestResponse, AiConfigView, PutAiConfigRequest, SuggestionCard, SuggestionItem,
    SuggestionsRequest, SuggestionsResponse, UserAiSetting,
};
use crate::models::friend::FriendshipStatus;
use crate::models::message::{Message, MessageSource};
use crate::models::persona;
use crate::models::user::User;
use crate::models::virtual_contact::Memory;
use crate::repos::Repos;
use crate::services::ai_cards;
use crate::services::reply::{
    ReplyContext, ReplyEngine, ReplyEngineError, ReplyGeneration, ToolSpec,
};

pub const AI_CONFIG_CIPHER_VERSION: &str = "v1";

/// Supported BYOK providers. DeepSeek/OpenRouter/OpenAI-compatible gateways use
/// `/chat/completions`; Anthropic uses `/messages`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiProvider {
    Openai,
    Anthropic,
    Deepseek,
    Openrouter,
    Custom,
}

impl AiProvider {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "openai" => Some(Self::Openai),
            "anthropic" => Some(Self::Anthropic),
            "deepseek" => Some(Self::Deepseek),
            "openrouter" => Some(Self::Openrouter),
            "custom" => Some(Self::Custom),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Openai => "openai",
            Self::Anthropic => "anthropic",
            Self::Deepseek => "deepseek",
            Self::Openrouter => "openrouter",
            Self::Custom => "custom",
        }
    }

    pub fn preset_base_url(&self) -> Option<&'static str> {
        match self {
            Self::Openai => Some("https://api.openai.com/v1"),
            Self::Anthropic => Some("https://api.anthropic.com/v1"),
            Self::Deepseek => Some("https://api.deepseek.com/v1"),
            Self::Openrouter => Some("https://openrouter.ai/api/v1"),
            Self::Custom => None,
        }
    }

    pub fn uses_anthropic_messages(&self) -> bool {
        matches!(self, Self::Anthropic)
    }
}

/// Decrypted runtime config (plaintext key exists only in memory and is never
/// logged/serialized in errors).
#[derive(Debug, Clone)]
pub struct ResolvedAiConfig {
    pub user_id: Uuid,
    pub provider: AiProvider,
    pub base_url: String,
    pub model: String,
    pub api_key: String,
}

impl ResolvedAiConfig {
    pub fn provider_name(&self) -> &'static str {
        self.provider.as_str()
    }

    /// Redacts the API key from arbitrary provider/network error text.
    pub fn redact(&self, text: &str) -> String {
        if self.api_key.is_empty() {
            return text.to_string();
        }
        text.replace(&self.api_key, "[redacted]")
    }

    /// Stable per-user session id for providers that require one (OpenCode Go).
    pub fn session_id(&self) -> String {
        format!("zakchat-{}", self.user_id)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

impl ChatMessage {
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user".to_string(),
            content: content.into(),
        }
    }
    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: "assistant".to_string(),
            content: content.into(),
        }
    }
    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: "system".to_string(),
            content: content.into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct LlmRequest {
    pub messages: Vec<ChatMessage>,
    pub max_tokens: u32,
    pub temperature: Option<f32>,
    /// Ask providers to emit a JSON object when supported.
    pub json: bool,
}

impl LlmRequest {
    pub fn new(messages: Vec<ChatMessage>, max_tokens: u32) -> Self {
        Self {
            messages,
            max_tokens,
            temperature: None,
            json: false,
        }
    }
    pub fn with_json(mut self, json: bool) -> Self {
        self.json = json;
        self
    }
    pub fn with_temperature(mut self, temperature: f32) -> Self {
        self.temperature = Some(temperature);
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmResponse {
    pub text: String,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub prompt_tokens: u32,
    #[serde(default)]
    pub completion_tokens: u32,
}

/// Sub-classification of transport-level failures (DNS / TCP connect / TLS /
/// request). The stable public `error_code` stays `network_error`; this kind
/// only sharpens logs and the user-facing Chinese message so a missing network
/// egress / DNS failure is no longer reported as a generic "network error".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkErrorKind {
    Dns,
    Connect,
    Tls,
    Request,
    Other,
}

impl NetworkErrorKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Dns => "dns",
            Self::Connect => "connect",
            Self::Tls => "tls",
            Self::Request => "request",
            Self::Other => "other",
        }
    }

    pub fn label_zh(&self) -> &'static str {
        match self {
            Self::Dns => "DNS 解析失败",
            Self::Connect => "连接失败",
            Self::Tls => "TLS 握手/证书校验失败",
            Self::Request => "请求发送失败",
            Self::Other => "网络错误",
        }
    }
}

impl std::fmt::Display for NetworkErrorKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, thiserror::Error)]
pub enum LlmError {
    #[error("AI provider is not configured")]
    NotConfigured,
    #[error("AI_CONFIG_SECRET is not configured on the server")]
    SecretMissing,
    #[error("stored API key could not be decrypted")]
    DecryptFailed,
    #[error("invalid AI configuration: {0}")]
    InvalidConfig(String),
    #[error("AI provider request timed out")]
    Timeout,
    #[error("AI provider rate limited the request")]
    RateLimited,
    #[error("AI provider rejected the API key (HTTP {status}): {message}")]
    AuthFailed { status: u16, message: String },
    #[error("AI provider returned HTTP {status}: {message}")]
    ProviderError { status: u16, message: String },
    #[error("AI provider network error ({kind}): {detail}")]
    Network {
        kind: NetworkErrorKind,
        detail: String,
    },
    #[error("AI provider returned an empty or malformed response")]
    InvalidResponse,
}

impl LlmError {
    /// Stable error code used in test results, suggestions responses,
    /// distillation failure records and reply trigger errors.
    ///
    /// Clear taxonomy: `invalid_api_key` (bad/forbidden key), `provider_http_400`
    /// (other upstream 400), `provider_http_error` (other upstream HTTP error),
    /// `network_timeout`, `network_error`, `rate_limited`, `invalid_response`.
    pub fn code(&self) -> &'static str {
        match self {
            LlmError::NotConfigured => "ai_not_configured",
            LlmError::SecretMissing => "ai_config_secret_not_configured",
            LlmError::DecryptFailed => "ai_config_unreadable",
            LlmError::InvalidConfig(_) => "ai_config_invalid",
            LlmError::Timeout => "network_timeout",
            LlmError::RateLimited => "rate_limited",
            LlmError::AuthFailed { .. } => "invalid_api_key",
            LlmError::ProviderError { status, .. } if *status == 400 => "provider_http_400",
            LlmError::ProviderError { .. } => "provider_http_error",
            LlmError::Network { .. } => "network_error",
            LlmError::InvalidResponse => "invalid_response",
        }
    }

    /// Network failure sub-kind (when the failure happened before an HTTP
    /// response was received).
    pub fn network_kind(&self) -> Option<NetworkErrorKind> {
        match self {
            LlmError::Network { kind, .. } => Some(*kind),
            _ => None,
        }
    }

    /// Upstream HTTP status (when the failure came from a provider response).
    pub fn upstream_status(&self) -> Option<u16> {
        match self {
            LlmError::AuthFailed { status, .. } | LlmError::ProviderError { status, .. } => {
                Some(*status)
            }
            _ => None,
        }
    }

    /// Sanitized (key-free, bounded) upstream error summary.
    pub fn upstream_message(&self) -> Option<&str> {
        match self {
            LlmError::AuthFailed { message, .. } | LlmError::ProviderError { message, .. }
                if !message.trim().is_empty() =>
            {
                Some(message.trim())
            }
            _ => None,
        }
    }

    /// Friendly, key-free Chinese message safe to return to clients.
    pub fn friendly_message(&self) -> String {
        match self {
            LlmError::NotConfigured => {
                "尚未配置 AI Key，请先在「我的 → AI 配置」中填写".to_string()
            }
            LlmError::SecretMissing => {
                "服务端未配置 AI_CONFIG_SECRET，暂无法读取或保存 AI Key".to_string()
            }
            LlmError::DecryptFailed => {
                "已保存的 AI Key 无法解密，请在「我的 → AI 配置」中重新填写".to_string()
            }
            LlmError::InvalidConfig(msg) => format!("AI 配置无效：{msg}"),
            LlmError::Timeout => {
                "请求模型服务超时（network_timeout），请检查网络或稍后重试".to_string()
            }
            LlmError::RateLimited => "模型服务请求过于频繁（rate_limited），请稍后重试".to_string(),
            LlmError::AuthFailed { status, message } => {
                if message.trim().is_empty() {
                    format!("模型服务认证失败（HTTP {status}），请检查 API Key 是否正确")
                } else {
                    format!(
                        "模型服务认证失败（HTTP {status}）：{}；请检查 API Key 是否正确",
                        message.trim()
                    )
                }
            }
            LlmError::ProviderError { status, message } => {
                let msg = message.trim();
                if *status == 404 {
                    if msg.is_empty() {
                        "模型服务接口地址不存在（HTTP 404），请检查 Base URL 是否正确".to_string()
                    } else {
                        format!(
                            "模型服务接口地址不存在（HTTP 404）：{msg}；请检查 Base URL 是否正确"
                        )
                    }
                } else if msg.is_empty() {
                    format!("模型服务返回错误（HTTP {status}），请稍后重试")
                } else {
                    format!("模型服务返回错误（HTTP {status}）：{msg}")
                }
            }
            LlmError::Network { kind, .. } => match kind {
                NetworkErrorKind::Dns => {
                    "无法解析模型服务域名（network_error: DNS 解析失败），请检查 Base URL 或服务端网络/DNS"
                        .to_string()
                }
                NetworkErrorKind::Connect => {
                    "无法连接到模型服务（network_error: 连接失败），请检查 Base URL、端口或服务端网络出口"
                        .to_string()
                }
                NetworkErrorKind::Tls => {
                    "连接模型服务时 TLS/证书校验失败（network_error: TLS 握手失败），请检查 Base URL 或证书配置"
                        .to_string()
                }
                NetworkErrorKind::Request => {
                    "模型服务请求发送失败（network_error），请稍后重试".to_string()
                }
                NetworkErrorKind::Other => {
                    "无法连接到模型服务（network_error: 网络错误），请检查 Base URL 或网络".to_string()
                }
            },
            LlmError::InvalidResponse => {
                "模型服务返回了无法解析的内容（invalid_response），请稍后重试".to_string()
            }
        }
    }
}

// ---------------------------------------------------------------------------
// AES-256-GCM encryption for API keys
// ---------------------------------------------------------------------------

fn derive_encryption_key(secret: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"zakchat-ai-config-v1:");
    hasher.update(secret.as_bytes());
    hasher.finalize().into()
}

/// Encrypts a plaintext API key as `v1:<base64(nonce)>:<base64(ciphertext+tag)>`.
pub fn encrypt_api_key(secret: &str, plaintext: &str) -> Result<String, String> {
    use aes_gcm::aead::{Aead, KeyInit};
    use aes_gcm::{aead::Nonce, Aes256Gcm};
    if secret.len() < 32 {
        return Err("AI_CONFIG_SECRET must be at least 32 characters".to_string());
    }
    let key = derive_encryption_key(secret);
    let cipher =
        Aes256Gcm::new_from_slice(&key).map_err(|_| "invalid encryption key".to_string())?;
    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let nonce =
        Nonce::<Aes256Gcm>::try_from(&nonce_bytes[..]).map_err(|_| "invalid nonce".to_string())?;
    let ciphertext = cipher
        .encrypt(&nonce, plaintext.as_bytes())
        .map_err(|_| "encryption failed".to_string())?;
    let b64 = base64::engine::general_purpose::STANDARD;
    Ok(format!(
        "{AI_CONFIG_CIPHER_VERSION}:{}:{}",
        b64.encode(nonce_bytes),
        b64.encode(ciphertext)
    ))
}

pub fn decrypt_api_key(secret: &str, stored: &str) -> Result<String, String> {
    use aes_gcm::aead::{Aead, KeyInit};
    use aes_gcm::{aead::Nonce, Aes256Gcm};
    let mut parts = stored.splitn(3, ':');
    let version = parts.next().unwrap_or("");
    let nonce_b64 = parts.next().unwrap_or("");
    let ct_b64 = parts.next().unwrap_or("");
    if version != AI_CONFIG_CIPHER_VERSION || nonce_b64.is_empty() || ct_b64.is_empty() {
        return Err("unsupported ciphertext format".to_string());
    }
    let b64 = base64::engine::general_purpose::STANDARD;
    let nonce_bytes = b64
        .decode(nonce_b64)
        .map_err(|_| "invalid nonce".to_string())?;
    let ciphertext = b64
        .decode(ct_b64)
        .map_err(|_| "invalid ciphertext".to_string())?;
    let key = derive_encryption_key(secret);
    let cipher =
        Aes256Gcm::new_from_slice(&key).map_err(|_| "invalid encryption key".to_string())?;
    let nonce =
        Nonce::<Aes256Gcm>::try_from(&nonce_bytes[..]).map_err(|_| "invalid nonce".to_string())?;
    let plaintext = cipher
        .decrypt(&nonce, ciphertext.as_slice())
        .map_err(|_| "decryption failed".to_string())?;
    String::from_utf8(plaintext).map_err(|_| "invalid plaintext".to_string())
}

pub fn key_last4(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    let start = chars.len().saturating_sub(4);
    chars[start..].iter().collect()
}

// ---------------------------------------------------------------------------
// Validation + unified LLM client
// ---------------------------------------------------------------------------

/// Whether a path segment looks like an API version (`v1`, `v1beta`, `v4`, ...).
fn is_version_segment(seg: &str) -> bool {
    let s = seg.trim();
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if first != 'v' && first != 'V' {
        return false;
    }
    let rest: String = chars.collect();
    rest.chars()
        .next()
        .map(|c| c.is_ascii_digit())
        .unwrap_or(false)
        && rest
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// Validates and normalizes a user-supplied provider Base URL into the canonical
/// API root (without the trailing `/chat/completions` or `/messages` endpoint).
///
/// Accepted forms (all normalize to `https://api.deepseek.com/v1`):
/// - `https://api.deepseek.com`
/// - `https://api.deepseek.com/`
/// - `https://api.deepseek.com/v1`
/// - `https://api.deepseek.com/v1/`
/// - `https://api.deepseek.com/chat/completions`
/// - `https://api.deepseek.com/v1/chat/completions`
///
/// Anthropic likewise maps `https://api.anthropic.com[/v1][/messages]` to
/// `https://api.anthropic.com/v1`. Non-versioned custom bases such as
/// `https://opencode.ai/inference/go` get `/v1` appended, and paths already
/// containing a version segment (`/api/paas/v4`, `/v1beta/openai`, `/api/v1`)
/// are preserved as-is.
pub fn validate_base_url(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 512 {
        return Err(AppError::validation(
            "base_url",
            "base_url 必须是有效的 http(s) 地址（≤512 字符）",
        ));
    }
    let mut parsed = url::Url::parse(trimmed)
        .map_err(|_| AppError::validation("base_url", "base_url 必须是有效的 http(s) 地址"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(AppError::validation(
            "base_url",
            "base_url 仅支持 http/https",
        ));
    }
    if parsed.host_str().map(|h| h.is_empty()).unwrap_or(true) {
        return Err(AppError::validation("base_url", "base_url 缺少主机名"));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(AppError::validation(
            "base_url",
            "base_url 不能包含用户名或密码",
        ));
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err(AppError::validation(
            "base_url",
            "base_url 不能包含查询参数（?）或锚点（#）",
        ));
    }
    let mut path = parsed.path().trim_end_matches('/').to_string();
    // Strip terminal endpoint paths users commonly paste as Base URL.
    loop {
        let mut stripped = false;
        for suffix in ["/chat/completions", "/completions", "/messages"] {
            if path.ends_with(suffix) {
                path.truncate(path.len() - suffix.len());
                stripped = true;
            }
        }
        if !stripped {
            break;
        }
    }
    if path.is_empty() || !path.split('/').any(is_version_segment) {
        path.push_str("/v1");
    }
    parsed.set_path(&path);
    parsed.set_query(None);
    parsed.set_fragment(None);
    Ok(parsed.to_string().trim_end_matches('/').to_string())
}

pub fn normalize_base_url(provider: AiProvider, raw: &str) -> AppResult<String> {
    let _ = provider;
    validate_base_url(raw)
}

/// Builds the concrete chat endpoint from a canonical Base URL.
pub fn endpoint_url(provider: AiProvider, base_url: &str) -> String {
    let root = base_url.trim_end_matches('/');
    if provider.uses_anthropic_messages() {
        format!("{root}/messages")
    } else {
        format!("{root}/chat/completions")
    }
}

fn is_opencode_host(base_url: &str) -> bool {
    url::Url::parse(base_url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase()))
        .map(|h| h == "opencode.ai" || h.ends_with(".opencode.ai"))
        .unwrap_or(false)
}

pub fn resolve_base_url(provider: AiProvider, custom_base_url: Option<&str>) -> AppResult<String> {
    match custom_base_url.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => normalize_base_url(provider, raw),
        None => match provider.preset_base_url() {
            Some(url) => Ok(url.to_string()),
            None => Err(AppError::validation(
                "base_url",
                "provider=custom 时必须填写 base_url",
            )),
        },
    }
}

fn validate_model(raw: &str) -> AppResult<String> {
    let model = raw.trim();
    if model.is_empty() || model.chars().count() > 128 {
        return Err(AppError::validation(
            "model",
            "model 不能为空且不超过 128 字符",
        ));
    }
    if model.contains(['\r', '\n', '\t']) {
        return Err(AppError::validation("model", "model 不能包含控制字符"));
    }
    Ok(model.to_string())
}

/// Unified LLM client used by smart suggestions, virtual contact replies and
/// persona distillation. Key stays on the host; sandboxes never see it.
pub struct LlmClient {
    http: reqwest::Client,
    timeout: Duration,
}

impl LlmClient {
    pub fn new(timeout: Duration) -> Self {
        let http = reqwest::Client::builder()
            .timeout(timeout)
            .no_proxy()
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { http, timeout }
    }

    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    pub async fn complete(
        &self,
        config: &ResolvedAiConfig,
        request: &LlmRequest,
    ) -> Result<LlmResponse, LlmError> {
        let result = self.complete_once(config, request).await;
        // Some OpenAI-compatible gateways reject `response_format` with HTTP
        // 400/422 (or only accept a different JSON mode). Retry once without it;
        // both the suggestions and distillation prompts already demand pure JSON.
        if request.json {
            if let Err(LlmError::ProviderError { status, message }) = &result {
                if matches!(*status, 400 | 422) && json_mode_unsupported(message) {
                    tracing::warn!(
                        provider = config.provider_name(),
                        model = %config.model,
                        "AI provider rejected response_format; retrying without JSON mode"
                    );
                    let mut plain = request.clone();
                    plain.json = false;
                    return self.complete_once(config, &plain).await;
                }
            }
        }
        result
    }

    async fn complete_once(
        &self,
        config: &ResolvedAiConfig,
        request: &LlmRequest,
    ) -> Result<LlmResponse, LlmError> {
        if config.provider.uses_anthropic_messages() {
            self.complete_anthropic(config, request).await
        } else {
            self.complete_openai_compatible(config, request).await
        }
    }

    async fn complete_openai_compatible(
        &self,
        config: &ResolvedAiConfig,
        request: &LlmRequest,
    ) -> Result<LlmResponse, LlmError> {
        let endpoint = endpoint_url(config.provider, &config.base_url);
        let mut body = json!({
            "model": config.model,
            "messages": request.messages,
            "max_tokens": request.max_tokens,
        });
        if let Some(t) = request.temperature {
            body["temperature"] = json!(t);
        }
        if request.json {
            body["response_format"] = json!({"type": "json_object"});
        }
        let mut req = self
            .http
            .post(&endpoint)
            .header("authorization", format!("Bearer {}", config.api_key))
            .header("content-type", "application/json");
        // OpenCode Go requires a stable session id header to route chat
        // requests; without it the gateway rejects with HTTP 400
        // `MissingSessionID`. Sending it is harmless for other providers.
        if is_opencode_host(&config.base_url) {
            req = req.header("x-opencode-session", config.session_id());
        }
        let resp = req
            .json(&body)
            .send()
            .await
            .map_err(|e| map_reqwest_error(config, e))?;
        let status = resp.status();
        let text = resp
            .text()
            .await
            .map_err(|e| map_reqwest_error(config, e))?;
        if !status.is_success() {
            return Err(map_http_error(config, status.as_u16(), &text));
        }
        let parsed: Value = serde_json::from_str(&text).map_err(|_| LlmError::InvalidResponse)?;
        let content = parsed
            .pointer("/choices/0/message/content")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .or_else(|| {
                // Some OpenAI-compatible providers return content as segments.
                parsed
                    .pointer("/choices/0/message/content")
                    .and_then(|v| v.as_array())
                    .map(|parts| {
                        parts
                            .iter()
                            .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
                            .collect::<Vec<_>>()
                            .join("")
                    })
            })
            .unwrap_or_default();
        if content.trim().is_empty() {
            return Err(LlmError::InvalidResponse);
        }
        Ok(LlmResponse {
            text: content,
            model: parsed
                .get("model")
                .and_then(|v| v.as_str())
                .map(str::to_string),
            prompt_tokens: parsed
                .pointer("/usage/prompt_tokens")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32,
            completion_tokens: parsed
                .pointer("/usage/completion_tokens")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32,
        })
    }

    async fn complete_anthropic(
        &self,
        config: &ResolvedAiConfig,
        request: &LlmRequest,
    ) -> Result<LlmResponse, LlmError> {
        let endpoint = endpoint_url(config.provider, &config.base_url);
        let mut system_parts: Vec<String> = Vec::new();
        let mut messages: Vec<Value> = Vec::new();
        for msg in &request.messages {
            if msg.role == "system" {
                system_parts.push(msg.content.clone());
            } else {
                let role = if msg.role == "assistant" {
                    "assistant"
                } else {
                    "user"
                };
                messages.push(json!({"role": role, "content": msg.content}));
            }
        }
        if messages.is_empty() {
            messages.push(json!({"role": "user", "content": "ping"}));
        }
        let mut body = json!({
            "model": config.model,
            "max_tokens": request.max_tokens,
            "messages": messages,
        });
        if !system_parts.is_empty() {
            body["system"] = json!(system_parts.join("\n\n"));
        }
        if let Some(t) = request.temperature {
            body["temperature"] = json!(t);
        }
        let mut req = self
            .http
            .post(&endpoint)
            .header("x-api-key", &config.api_key)
            .header("anthropic-version", "2023-06-01")
            .header("content-type", "application/json");
        if is_opencode_host(&config.base_url) {
            req = req.header("x-opencode-session", config.session_id());
        }
        let resp = req
            .json(&body)
            .send()
            .await
            .map_err(|e| map_reqwest_error(config, e))?;
        let status = resp.status();
        let text = resp
            .text()
            .await
            .map_err(|e| map_reqwest_error(config, e))?;
        if !status.is_success() {
            return Err(map_http_error(config, status.as_u16(), &text));
        }
        let parsed: Value = serde_json::from_str(&text).map_err(|_| LlmError::InvalidResponse)?;
        let content = parsed
            .get("content")
            .and_then(|v| v.as_array())
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| {
                        if item.get("type").and_then(|t| t.as_str()) == Some("text") {
                            item.get("text").and_then(|t| t.as_str())
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("")
            })
            .unwrap_or_default();
        if content.trim().is_empty() {
            return Err(LlmError::InvalidResponse);
        }
        Ok(LlmResponse {
            text: content,
            model: parsed
                .get("model")
                .and_then(|v| v.as_str())
                .map(str::to_string),
            prompt_tokens: parsed
                .pointer("/usage/input_tokens")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32,
            completion_tokens: parsed
                .pointer("/usage/output_tokens")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32,
        })
    }
}

fn json_mode_unsupported(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    [
        "response_format",
        "response format",
        "json_object",
        "json mode",
        "json_mode",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

/// Classifies a transport-level `reqwest` failure (DNS / TLS / connect /
/// request) using the error chain so callers/logs can tell a missing network
/// egress or DNS failure apart from a TLS or connection refusal.
pub fn classify_reqwest_error(err: &reqwest::Error) -> NetworkErrorKind {
    let mut hay = err.to_string().to_ascii_lowercase();
    let mut source = std::error::Error::source(err);
    while let Some(s) = source {
        hay.push(' ');
        hay.push_str(&s.to_string().to_ascii_lowercase());
        source = s.source();
    }
    const DNS_MARKERS: &[&str] = &[
        "dns error",
        "failed to lookup address",
        "name or service not known",
        "nodename nor servname",
        "temporary failure in name resolution",
        "no address associated",
        "could not resolve",
        "dns",
    ];
    const TLS_MARKERS: &[&str] = &[
        "tls",
        "ssl",
        "certificate",
        "handshake",
        "unknown issuer",
        "invalid peer",
    ];
    const CONNECT_MARKERS: &[&str] = &[
        "connection refused",
        "connection reset",
        "connect error",
        "network is unreachable",
        "no route to host",
        "host unreachable",
        "connection aborted",
        "broken pipe",
        "connect timeout",
    ];
    let has = |markers: &[&str]| markers.iter().any(|marker| hay.contains(marker));
    if has(DNS_MARKERS) {
        NetworkErrorKind::Dns
    } else if has(TLS_MARKERS) {
        NetworkErrorKind::Tls
    } else if err.is_connect() || has(CONNECT_MARKERS) {
        NetworkErrorKind::Connect
    } else if err.is_request() {
        NetworkErrorKind::Request
    } else {
        NetworkErrorKind::Other
    }
}

fn map_reqwest_error(config: &ResolvedAiConfig, err: reqwest::Error) -> LlmError {
    if err.is_timeout() {
        return LlmError::Timeout;
    }
    let kind = classify_reqwest_error(&err);
    let raw = err.without_url().to_string();
    let mut detail: String = config.redact(&raw).chars().take(240).collect();
    if detail.trim().is_empty() {
        detail = kind.label_zh().to_string();
    }
    LlmError::Network { kind, detail }
}

fn sanitize_upstream_message(config: &ResolvedAiConfig, raw: &str) -> String {
    let compact = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let redacted = config.redact(&compact);
    let mut out: String = redacted.chars().take(300).collect();
    if redacted.chars().count() > 300 {
        out.push('…');
    }
    out.trim().to_string()
}

fn looks_like_auth_error(status: u16, kind: &str, code: &str, message: &str) -> bool {
    if matches!(status, 401 | 403) {
        return true;
    }
    let hay = format!(
        "{} {} {}",
        kind.to_ascii_lowercase(),
        code.to_ascii_lowercase(),
        message.to_ascii_lowercase()
    );
    const MARKERS: &[&str] = &[
        "invalid_api_key",
        "invalid api key",
        "incorrect api key",
        "invalid x-api-key",
        "invalid credential",
        "invalid_credentials",
        "authentication_error",
        "authentication failed",
        "invalid authentication",
        "unauthorized",
        "api key is invalid",
        "api key not valid",
        "api key expired",
        "api key missing",
        "missing api key",
        "missing x-api-key",
        "登录凭证",
    ];
    if MARKERS.iter().any(|m| hay.contains(m)) {
        return true;
    }
    hay.contains("api key")
        && (hay.contains("invalid")
            || hay.contains("incorrect")
            || hay.contains("expired")
            || hay.contains("missing")
            || hay.contains("revoked")
            || hay.contains("denied"))
}

fn map_http_error(config: &ResolvedAiConfig, status: u16, body: &str) -> LlmError {
    let parsed = serde_json::from_str::<Value>(body).ok();
    let json_message = parsed.as_ref().and_then(|v| {
        v.pointer("/error/message")
            .and_then(|m| m.as_str())
            .or_else(|| v.get("message").and_then(|m| m.as_str()))
            .or_else(|| v.get("detail").and_then(|m| m.as_str()))
            .map(str::to_string)
    });
    let kind = parsed
        .as_ref()
        .and_then(|v| {
            v.pointer("/error/type")
                .and_then(|t| t.as_str())
                .or_else(|| v.get("type").and_then(|t| t.as_str()))
        })
        .unwrap_or("");
    let code = parsed
        .as_ref()
        .and_then(|v| {
            v.pointer("/error/code")
                .and_then(|t| t.as_str())
                .or_else(|| v.get("code").and_then(|t| t.as_str()))
        })
        .unwrap_or("");
    let raw_message = json_message
        .filter(|m| !m.trim().is_empty())
        .unwrap_or_else(|| body.chars().take(300).collect());
    let base_message = sanitize_upstream_message(config, &raw_message);
    let label = if !kind.trim().is_empty() {
        kind.trim()
    } else {
        code.trim()
    };
    let message = if !label.is_empty()
        && !base_message
            .to_ascii_lowercase()
            .contains(&label.to_ascii_lowercase())
    {
        sanitize_upstream_message(config, &format!("{label}: {base_message}"))
    } else {
        base_message
    };
    if looks_like_auth_error(status, kind, code, &message) {
        return LlmError::AuthFailed { status, message };
    }
    match status {
        429 => LlmError::RateLimited,
        _ => LlmError::ProviderError { status, message },
    }
}

// ---------------------------------------------------------------------------
// AiService
// ---------------------------------------------------------------------------

type SuggestionsCache = Arc<Mutex<HashMap<(Uuid, String), (DateTime<Utc>, SuggestionsResponse)>>>;

pub struct AiService {
    repos: Repos,
    secret: Option<String>,
    client: LlmClient,
    suggestions_cache_secs: u64,
    suggestions_rate_limit_per_min: u32,
    cache: SuggestionsCache,
    suggestion_calls: Arc<Mutex<HashMap<Uuid, VecDeque<Instant>>>>,
    suggestion_locks: Arc<Mutex<HashMap<Uuid, Arc<Mutex<()>>>>>,
}

impl AiService {
    pub fn from_config(config: &Config, repos: Repos) -> Self {
        Self {
            repos,
            secret: config.ai_config_secret.clone(),
            client: LlmClient::new(Duration::from_millis(config.ai_request_timeout_ms)),
            suggestions_cache_secs: config.ai_suggestions_cache_secs,
            suggestions_rate_limit_per_min: config.ai_suggestions_rate_limit_per_min,
            cache: Arc::new(Mutex::new(HashMap::new())),
            suggestion_calls: Arc::new(Mutex::new(HashMap::new())),
            suggestion_locks: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn client(&self) -> &LlmClient {
        &self.client
    }

    pub fn secret_configured(&self) -> bool {
        self.secret.is_some()
    }

    pub async fn get_config_view(&self, user_id: Uuid) -> AppResult<AiConfigView> {
        let row = self.repos.ai_settings.find_ai_setting(user_id).await?;
        Ok(match row {
            Some(row) => AiConfigView::from_setting(&row),
            None => AiConfigView::empty(),
        })
    }

    pub async fn put_config(
        &self,
        user_id: Uuid,
        req: PutAiConfigRequest,
    ) -> AppResult<AiConfigView> {
        let provider = AiProvider::parse(&req.provider).ok_or_else(|| {
            AppError::validation(
                "provider",
                "provider 必须是 openai/anthropic/deepseek/openrouter/custom",
            )
        })?;
        let model = validate_model(&req.model)?;
        let base_url = resolve_base_url(provider, req.base_url.as_deref())?;
        let existing = self.repos.ai_settings.find_ai_setting(user_id).await?;
        let now = Utc::now();

        let new_key = req
            .api_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let (encrypted, last4) = if let Some(key) = new_key {
            if key.chars().count() < 3 || key.chars().count() > 512 {
                return Err(AppError::validation(
                    "api_key",
                    "api_key 长度必须在 3 到 512 字符之间",
                ));
            }
            if key.contains(['\r', '\n']) {
                return Err(AppError::validation("api_key", "api_key 不能包含换行"));
            }
            let secret = self.secret.as_deref().ok_or_else(|| {
                AppError::unavailable_code(
                    "ai_config_secret_not_configured",
                    "服务端未配置 AI_CONFIG_SECRET，拒绝保存 API Key",
                )
            })?;
            let encrypted = encrypt_api_key(secret, key)
                .map_err(|e| AppError::internal(anyhow::anyhow!("encrypt api key failed: {e}")))?;
            (encrypted, key_last4(key))
        } else {
            let Some(existing) = &existing else {
                return Err(AppError::validation(
                    "api_key",
                    "首次保存 AI 配置必须提供 api_key",
                ));
            };
            (
                existing.api_key_encrypted.clone(),
                existing.api_key_last4.clone(),
            )
        };

        let row = UserAiSetting {
            user_id,
            provider: provider.as_str().to_string(),
            base_url: Some(base_url),
            model,
            api_key_encrypted: encrypted,
            api_key_last4: last4,
            key_version: existing.as_ref().map(|e| e.key_version).unwrap_or(1),
            created_at: existing.as_ref().map(|e| e.created_at).unwrap_or(now),
            updated_at: now,
        };
        let saved = self.repos.ai_settings.upsert_ai_setting(row).await?;
        Ok(AiConfigView::from_setting(&saved))
    }

    pub async fn delete_config(&self, user_id: Uuid) -> AppResult<()> {
        self.repos.ai_settings.delete_ai_setting(user_id).await?;
        self.cache
            .lock()
            .await
            .retain(|(uid, _), _| *uid != user_id);
        self.suggestion_calls.lock().await.remove(&user_id);
        Ok(())
    }

    /// Loads + decrypts the user's config. `Ok(None)` = no config saved.
    pub async fn resolved_config(
        &self,
        user_id: Uuid,
    ) -> Result<Option<ResolvedAiConfig>, LlmError> {
        let Some(row) = self
            .repos
            .ai_settings
            .find_ai_setting(user_id)
            .await
            .map_err(|e| LlmError::InvalidConfig(e.to_string()))?
        else {
            return Ok(None);
        };
        let Some(secret) = self.secret.as_deref() else {
            return Err(LlmError::SecretMissing);
        };
        let provider = AiProvider::parse(&row.provider).ok_or_else(|| {
            LlmError::InvalidConfig(format!("unsupported provider {}", row.provider))
        })?;
        let base_url = resolve_base_url(provider, row.base_url.as_deref())
            .map_err(|e| LlmError::InvalidConfig(e.to_string()))?;
        let api_key =
            decrypt_api_key(secret, &row.api_key_encrypted).map_err(|_| LlmError::DecryptFailed)?;
        Ok(Some(ResolvedAiConfig {
            user_id,
            provider,
            base_url,
            model: row.model,
            api_key,
        }))
    }

    /// Completes a request using the user's BYOK config.
    pub async fn complete_for_user(
        &self,
        user_id: Uuid,
        request: &LlmRequest,
    ) -> Result<LlmResponse, LlmError> {
        let Some(config) = self.resolved_config(user_id).await? else {
            return Err(LlmError::NotConfigured);
        };
        self.client.complete(&config, request).await
    }

    /// `POST /api/v1/me/ai-config/test`: makes one lightweight real completion
    /// call. Upstream failures return `ok=false` + friendly code/message (never
    /// the key); missing config is a 400 `ai_not_configured`.
    pub async fn test_config(&self, user_id: Uuid) -> AppResult<AiConfigTestResponse> {
        let row = self.repos.ai_settings.find_ai_setting(user_id).await?;
        let Some(row) = row else {
            return Err(AppError::bad_request_code(
                "ai_not_configured",
                "尚未配置 AI Key，请先保存配置",
            ));
        };
        let config = match self.resolved_config(user_id).await {
            Ok(Some(config)) => config,
            Ok(None) => {
                return Err(AppError::bad_request_code(
                    "ai_not_configured",
                    "尚未配置 AI Key，请先保存配置",
                ))
            }
            Err(err) => {
                return Ok(AiConfigTestResponse {
                    ok: false,
                    provider: Some(row.provider.clone()),
                    model: Some(row.model.clone()),
                    latency_ms: None,
                    code: Some(err.code().to_string()),
                    message: Some(err.friendly_message()),
                    upstream_status: err.upstream_status(),
                    upstream_message: err.upstream_message().map(str::to_string),
                });
            }
        };
        let started = Instant::now();
        // Minimal real request: a tiny max_tokens reply verifies endpoint,
        // auth header/version and response parsing without meaningful cost.
        let request = LlmRequest::new(vec![ChatMessage::user("ping")], 16);
        match self.client.complete(&config, &request).await {
            Ok(_) => Ok(AiConfigTestResponse {
                ok: true,
                provider: Some(config.provider_name().to_string()),
                model: Some(config.model.clone()),
                latency_ms: Some(started.elapsed().as_millis() as u64),
                code: None,
                message: Some("连接成功".to_string()),
                upstream_status: None,
                upstream_message: None,
            }),
            Err(err) => Ok(AiConfigTestResponse {
                ok: false,
                provider: Some(config.provider_name().to_string()),
                model: Some(config.model.clone()),
                latency_ms: Some(started.elapsed().as_millis() as u64),
                code: Some(err.code().to_string()),
                message: Some(err.friendly_message()),
                upstream_status: err.upstream_status(),
                upstream_message: err.upstream_message().map(str::to_string),
            }),
        }
    }

    /// `POST /api/v1/ai/suggestions`: collects real context server-side and
    /// asks the user's BYOK model to author 3-5 free-form HTML cards (plus a
    /// legacy `items` summary). Supports cached default, `refresh` (new batch)
    /// and `replace` (single card, other cards preserved). Never fabricates
    /// cards/items on failure and never accepts sensitive client fields.
    pub async fn suggestions(
        &self,
        user: &User,
        req: &SuggestionsRequest,
    ) -> AppResult<SuggestionsResponse> {
        let now = Utc::now();
        let mode = resolve_suggestion_mode(req)?;
        let replace_card_id = validate_replace_card_id(req.replace_card_id.as_deref())?;
        let raw_hint = req.hint.as_deref().or(req.context.as_deref());
        let hint_field = if req.hint.is_some() {
            "hint"
        } else {
            "context"
        };
        let hint: Option<String> = raw_hint
            .map(str::trim)
            .filter(|h| !h.is_empty())
            .map(|h| h.to_string());
        if let Some(h) = &hint {
            if h.chars().count() > 200 {
                return Err(AppError::validation(
                    hint_field,
                    format!("{hint_field} 不能超过 200 字符"),
                ));
            }
        }
        let cache_key = (user.id, hint_key(hint.as_deref()));

        // Serialize per-user cache/generation mutations (refresh/replace/double
        // clicks) so last-writer-wins cannot drop a replacement or regress to an
        // older batch.
        let user_lock = {
            let mut locks = self.suggestion_locks.lock().await;
            locks
                .entry(user.id)
                .or_insert_with(|| Arc::new(Mutex::new(())))
                .clone()
        };
        let _user_guard = user_lock.lock().await;

        let cached_entry = self.cache.lock().await.get(&cache_key).cloned();

        // Default mode serves the short-lived per-(user, hint) cache (status=ok only).
        if mode == SuggestionMode::Default && self.suggestions_cache_secs > 0 {
            if let Some((at, cached)) = &cached_entry {
                if cached.status == "ok"
                    && now.signed_duration_since(*at).num_seconds()
                        < self.suggestions_cache_secs as i64
                {
                    let mut hit = cached.clone();
                    hit.cached = true;
                    hit.generated_at = *at;
                    hit.replaced_card_id = None;
                    return Ok(hit);
                }
            }
        }

        let config = match self.resolved_config(user.id).await {
            Ok(Some(config)) => config,
            Ok(None) | Err(LlmError::NotConfigured) => {
                return Ok(self.degraded(
                    now,
                    "ai_not_configured",
                    "尚未配置 AI Key，请先在「我的 → AI 配置」中填写",
                ))
            }
            Err(err) => {
                return Ok(self.degraded(now, err.code(), &err.friendly_message()));
            }
        };

        self.check_suggestion_rate_limit(user.id).await?;

        let facts = self.collect_suggestion_context(user).await?;

        // Single-card replace: keep other cached cards and ask for exactly one
        // fresh replacement card. Without a matching cached card, fall through
        // to a full refresh batch.
        let replace_prev: Option<SuggestionsResponse> = if mode == SuggestionMode::Replace {
            match replace_card_id.as_deref() {
                Some(target) => {
                    let from_key = cached_entry.as_ref().and_then(|(_, prev)| {
                        (prev.status == "ok" && prev.cards.iter().any(|c| c.id == target))
                            .then(|| prev.clone())
                    });
                    if from_key.is_some() {
                        from_key
                    } else {
                        let cache = self.cache.lock().await;
                        cache
                            .iter()
                            .filter(|((uid, _), _)| *uid == user.id)
                            .filter(|(_, (_, prev))| {
                                prev.status == "ok" && prev.cards.iter().any(|c| c.id == target)
                            })
                            .max_by_key(|(_, (at, _))| *at)
                            .map(|(_, (_, prev))| prev.clone())
                    }
                }
                None => None,
            }
        } else {
            None
        };

        if let (Some(target_id), Some(prev)) = (replace_card_id.as_deref(), replace_prev.as_ref()) {
            return self
                .replace_single_card(
                    &config,
                    now,
                    &facts,
                    hint.as_deref(),
                    prev,
                    target_id,
                    &cache_key,
                )
                .await;
        }

        let previous = cached_entry
            .as_ref()
            .map(|(_, prev)| prev)
            .filter(|prev| prev.status == "ok");
        let want_new_batch = mode != SuggestionMode::Default;
        let system = suggestions_system_prompt();
        let mut last_error: Option<LlmError> = None;

        for _attempt in 0..2 {
            let seed = rand::thread_rng().next_u32();
            let user_prompt = build_suggestion_cards_user_prompt(
                &facts,
                hint.as_deref(),
                seed,
                want_new_batch,
                previous,
                None,
            );
            let request = LlmRequest::new(
                vec![
                    ChatMessage::system(system.clone()),
                    ChatMessage::user(user_prompt),
                ],
                4096,
            )
            .with_temperature(if want_new_batch { 0.95 } else { 0.75 })
            .with_json(true);
            match self.client.complete(&config, &request).await {
                Ok(resp) => match ai_cards::parse_ai_output(&resp.text, now) {
                    Some(parsed) => {
                        let response = SuggestionsResponse {
                            status: "ok".to_string(),
                            degraded: false,
                            items: parsed.items,
                            cards: parsed.cards,
                            generated_at: now,
                            cached: false,
                            replaced_card_id: None,
                            error_code: None,
                            message: None,
                        };
                        if self.suggestions_cache_secs > 0 {
                            self.cache
                                .lock()
                                .await
                                .insert(cache_key.clone(), (now, response.clone()));
                        }
                        return Ok(response);
                    }
                    None => {
                        last_error = Some(LlmError::InvalidResponse);
                    }
                },
                Err(err) => {
                    last_error = Some(err.clone());
                    if matches!(err, LlmError::AuthFailed { .. } | LlmError::NotConfigured) {
                        break;
                    }
                }
            }
        }
        let err = last_error.unwrap_or(LlmError::InvalidResponse);
        Ok(self.degraded(now, err.code(), &err.friendly_message()))
    }

    async fn check_suggestion_rate_limit(&self, user_id: Uuid) -> AppResult<()> {
        if self.suggestions_rate_limit_per_min == 0 {
            return Ok(());
        }
        let limit = self.suggestions_rate_limit_per_min as usize;
        let mut calls = self.suggestion_calls.lock().await;
        let window = Duration::from_secs(60);
        let now = Instant::now();
        let queue = calls.entry(user_id).or_default();
        while let Some(front) = queue.front() {
            if now.duration_since(*front) >= window {
                queue.pop_front();
            } else {
                break;
            }
        }
        if queue.len() >= limit {
            let oldest = *queue.front().unwrap_or(&now);
            let retry_after = 60u64
                .saturating_sub(now.duration_since(oldest).as_secs())
                .max(1);
            return Err(AppError::rate_limited(
                retry_after,
                format!("AI 卡片生成过于频繁，请 {retry_after} 秒后再试"),
            ));
        }
        queue.push_back(now);
        Ok(())
    }

    /// Replaces one card from the previous cached set, preserving all others.
    /// The replacement card keeps the requested `replace_card_id`.
    #[allow(clippy::too_many_arguments)]
    async fn replace_single_card(
        &self,
        config: &ResolvedAiConfig,
        now: DateTime<Utc>,
        facts: &str,
        hint: Option<&str>,
        prev: &SuggestionsResponse,
        target_id: &str,
        cache_key: &(Uuid, String),
    ) -> AppResult<SuggestionsResponse> {
        let system = suggestions_system_prompt();
        let mut last_error: Option<LlmError> = None;
        for _attempt in 0..2 {
            let seed = rand::thread_rng().next_u32();
            let user_prompt = build_suggestion_cards_user_prompt(
                facts,
                hint,
                seed,
                true,
                Some(prev),
                Some(target_id),
            );
            let request = LlmRequest::new(
                vec![
                    ChatMessage::system(system.clone()),
                    ChatMessage::user(user_prompt),
                ],
                2048,
            )
            .with_temperature(1.0)
            .with_json(true);
            match self.client.complete(config, &request).await {
                Ok(resp) => match ai_cards::parse_ai_single_card(&resp.text, now) {
                    Some(mut card) => {
                        card.id = target_id.to_string();
                        card.created_at = now;
                        let mut cards = prev.cards.clone();
                        let mut items = prev.items.clone();
                        if let Some(idx) = cards.iter().position(|c| c.id == target_id) {
                            cards[idx] = card.clone();
                            if let Some(item) = items.get_mut(idx) {
                                *item = ai_cards::derive_item(&card);
                            }
                        } else {
                            cards.push(card.clone());
                        }
                        if items.is_empty() {
                            items = cards
                                .iter()
                                .take(ai_cards::MAX_ITEMS)
                                .map(ai_cards::derive_item)
                                .collect();
                        }
                        let response = SuggestionsResponse {
                            status: "ok".to_string(),
                            degraded: false,
                            items,
                            cards,
                            generated_at: now,
                            cached: false,
                            replaced_card_id: Some(target_id.to_string()),
                            error_code: None,
                            message: None,
                        };
                        if self.suggestions_cache_secs > 0 {
                            // Cache stores a clean batch (no transient
                            // replaced_card_id marker); the response returned
                            // to this replace caller keeps the marker.
                            let mut cached = response.clone();
                            cached.replaced_card_id = None;
                            self.cache
                                .lock()
                                .await
                                .insert(cache_key.clone(), (now, cached));
                        }
                        return Ok(response);
                    }
                    None => {
                        last_error = Some(LlmError::InvalidResponse);
                    }
                },
                Err(err) => {
                    last_error = Some(err.clone());
                    if matches!(err, LlmError::AuthFailed { .. } | LlmError::NotConfigured) {
                        break;
                    }
                }
            }
        }
        let err = last_error.unwrap_or(LlmError::InvalidResponse);
        Ok(self.degraded(now, err.code(), &err.friendly_message()))
    }

    fn degraded(&self, now: DateTime<Utc>, code: &str, message: &str) -> SuggestionsResponse {
        SuggestionsResponse {
            status: if code == "ai_not_configured" {
                "ai_not_configured".to_string()
            } else {
                "ai_error".to_string()
            },
            degraded: true,
            items: Vec::new(),
            cards: Vec::new(),
            generated_at: now,
            cached: false,
            replaced_card_id: None,
            error_code: Some(code.to_string()),
            message: Some(message.to_string()),
        }
    }

    async fn collect_suggestion_context(&self, user: &User) -> AppResult<String> {
        let now = Utc::now();
        let weekday = match now.weekday() {
            chrono::Weekday::Mon => "星期一",
            chrono::Weekday::Tue => "星期二",
            chrono::Weekday::Wed => "星期三",
            chrono::Weekday::Thu => "星期四",
            chrono::Weekday::Fri => "星期五",
            chrono::Weekday::Sat => "星期六",
            chrono::Weekday::Sun => "星期日",
        };
        let unread = self
            .repos
            .messages
            .count_all_unread(user.id)
            .await
            .unwrap_or(0);

        let pending_requests = self
            .repos
            .friendships
            .list_for_user(user.id, Some(true), Some(FriendshipStatus::Pending), 20, 0)
            .await
            .map(|(rows, _)| rows.len())
            .unwrap_or(0);

        let friends = self
            .repos
            .friendships
            .list_accepted_with_users(user.id)
            .await?;
        let friend_ids: Vec<Uuid> = friends
            .iter()
            .map(|(f, _u)| {
                if f.requester_id == user.id {
                    f.addressee_id
                } else {
                    f.requester_id
                }
            })
            .filter(|id| *id != user.id)
            .collect();
        let friend_names: Vec<String> = friends
            .iter()
            .map(|(_f, u)| {
                u.display_name
                    .chars()
                    .take(16)
                    .collect::<String>()
                    .replace(['\n', '\r'], " ")
            })
            .filter(|name| !name.trim().is_empty())
            .take(5)
            .collect();
        let moments = self
            .repos
            .moments
            .list_feed(user.id, &friend_ids, None, 30)
            .await
            .unwrap_or_default();
        let today = now.date_naive();
        let today_moments: Vec<String> = moments
            .iter()
            .filter(|m| m.deleted_at.is_none() && m.created_at.date_naive() == today)
            .take(5)
            .map(|m| {
                let preview: String = m.content.chars().take(40).collect();
                format!("动态：{}", preview.replace(['\n', '\r'], " "))
            })
            .collect();

        let (owned, _) = self
            .repos
            .virtual_contacts
            .list_owned(user.id, false, 20, 0)
            .await
            .unwrap_or_default();
        let vc_lines: Vec<String> = owned
            .iter()
            .take(5)
            .map(|(u, vc)| {
                format!(
                    "角色「{}」：{}",
                    u.display_name.chars().take(16).collect::<String>(),
                    vc.tagline.chars().take(40).collect::<String>()
                )
            })
            .collect();

        let (conversations, _) = self
            .repos
            .conversations
            .list_user_conversations(user.id, 10, 0)
            .await
            .unwrap_or_default();
        let mut unread_conv_count = 0usize;
        for (conv, member) in conversations.iter().take(5) {
            let count = self
                .repos
                .messages
                .count_unread(conv.id, user.id, member.last_read_seq)
                .await
                .unwrap_or(0);
            if count > 0 {
                unread_conv_count += 1;
            }
        }

        let mut lines: Vec<String> = Vec::new();
        lines.push(format!(
            "当前时间（UTC）：{}（{}）",
            now.format("%Y-%m-%d %H:%M"),
            weekday
        ));
        lines.push(format!("当前日期：{}", now.format("%Y-%m-%d")));
        lines.push(format!("未读消息总数：{unread}"));
        lines.push(format!("有未读的会话数：{unread_conv_count}"));
        lines.push(format!("待处理好友申请：{pending_requests}"));
        lines.push(format!("好友数量：{}", friends.len()));
        if !friend_names.is_empty() {
            lines.push(format!("好友昵称（部分）：{}", friend_names.join("、")));
        }
        lines.push(format!("今日动态数：{}", today_moments.len()));
        for m in &today_moments {
            lines.push(format!("- {}", m));
        }
        lines.push(format!("近期可见动态数：{}", moments.len()));
        lines.push(format!("我创建的角色：{}", owned.len()));
        for v in &vc_lines {
            lines.push(format!("- {}", v));
        }
        if today_moments.is_empty() && owned.is_empty() && unread == 0 && pending_requests == 0 {
            lines.push(
                "暂无未读消息、待处理申请或今日动态；可围绕当前日期/时间创作轻松、温暖的小卡片。"
                    .to_string(),
            );
        }
        Ok(lines.join("\n"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SuggestionMode {
    Default,
    Refresh,
    Replace,
}

fn hint_key(hint: Option<&str>) -> String {
    hint.map(|h| h.trim().to_ascii_lowercase())
        .unwrap_or_default()
}

fn resolve_suggestion_mode(req: &SuggestionsRequest) -> AppResult<SuggestionMode> {
    let raw = req
        .mode
        .as_deref()
        .map(|m| m.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let mut mode = match raw.as_str() {
        "" | "default" => SuggestionMode::Default,
        "refresh" => SuggestionMode::Refresh,
        "replace" => SuggestionMode::Replace,
        other => {
            return Err(AppError::validation(
                "mode",
                format!("mode 必须是 default/refresh/replace，收到 `{other}`"),
            ))
        }
    };
    if req.refresh.unwrap_or(false) && mode == SuggestionMode::Default {
        mode = SuggestionMode::Refresh;
    }
    Ok(mode)
}

fn validate_replace_card_id(raw: Option<&str>) -> AppResult<Option<String>> {
    let Some(id) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let valid = id.chars().count() <= 64
        && id
            .chars()
            .next()
            .map(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            .unwrap_or(false)
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if !valid {
        return Err(AppError::validation(
            "replace_card_id",
            "replace_card_id 必须是 1-64 位小写字母/数字/-/_ 且以小写字母或数字开头",
        ));
    }
    Ok(Some(id.to_string()))
}

fn suggestions_system_prompt() -> String {
    let icons = ai_cards::SF_SYMBOL_ICONS.join("、");
    let routes = "open_chats、open_contacts、open_moments、open_me、compose_moment、open_ai_settings、open_notifications、open_appearance、open_about、open_storage、refresh_suggestions（或对应 zk://chats、zk://contacts、zk://moments、zk://me、zk://compose、zk://settings/ai、zk://refresh）";
    let lines: Vec<String> = vec![
        "你是 ZakChat 首页的 AI 建议画板设计师。请根据服务端提供的真实用户数据，为当前用户创作 3–5 张 mochi 风格的「画板式」建议卡片：每张卡片是一块可自由组合的画布，你用结构化 blocks 在画布上搭配图标、文本、时间轴、数据、进度、标签、引用、图表与按钮，客户端会用原生 Compose + Mochi 组件与 SF Symbols 渲染（不需要也不能输出样式代码）。".to_string(),
        "【一卡一建议（必须遵守）】每张卡片只表达 1 个独立、具体、可执行的建议；3–5 张卡分别对应 3–5 个不同建议，按重要/时效性排序。禁止把多个建议并列塞进同一张卡。".to_string(),
        "【构图必须多样（必须遵守）】3–5 张卡的 layout、块组合（blocks 类型序列）、accent 与视觉重心要明显不同，不要每张卡都写成「标题+正文」的普通列表。参考构图：① hero：大图标 + 标题 + 副标题 + timeline 时间轴 + button；② grid：stat 数据 + progress 进度条 + chips 标签 + button；③ stack：icon + quote 引用 + caption + chips；④ row：icon + 标题 + bars/sparkline 小图表 + button；⑤ title + timeline + divider + button 等。同一批里不要重复相同构图或相同 blocks 序列。".to_string(),
        "【内容要求】只能依据提供的真实事实与当前日期时间，不得编造数字/人名/聊天内容；中文简洁直接；没有值得建议的数据时可结合日期/时段给出轻松、温暖的小建议。每张卡必须有 1 个 text(title) 块作为标题（≤14 字）；说明文本 ≤60 字。".to_string(),
        "【输出形式（严格）】只输出 JSON 对象，**禁止输出任何 HTML/CSS/JS/SVG/Markdown/图片/插画/动画/emoji**；文字中也不要使用 emoji。".to_string(),
        "cards 每项字段：".to_string(),
        "- id：唯一 kebab-case（小写字母/数字/-/_，≤32 字符）；".to_string(),
        "- layout：可选，只能是 stack / row / grid / hero（默认 stack）；".to_string(),
        "- accent：可选，只能是 accent / accent2 / neutral；".to_string(),
        "- height：可选，卡片高度提示（整数 dp，96–420，可省略）；".to_string(),
        "- blocks：必填数组，1–12 个块，按渲染顺序排列；每个块可带布局提示：align（start/center/end，可选）、span（1–3，可选，grid 列宽）、size（sm/md/lg，可选，图标/文字大小）；".to_string(),
        "blocks 支持的 type（只能用这些；其他类型与非法字段会被忽略）：".to_string(),
        r#"- text：{"type":"text","role":"title|subtitle|body|caption","text":"≤标题14字/副标题20字/正文60字/说明24字"}；"#.to_string(),
        format!("- icon：{{\"type\":\"icon\",\"sf\":\"SF Symbols 名称\",\"size\":\"sm|md|lg\",\"tone\":\"accent|muted\"}}；sf 只能从以下白名单中选（禁止 emoji/Lucide/HTML/未知名称；不在白名单的 icon 块会被丢弃）：{icons}；"),
        r#"- timeline：{"type":"timeline","items":[{"time":"19:00","label":"≤12字","note":"可选≤24字","icon":"可选 SF Symbol"}]}（2–4 项，最多 6 项）；"#.to_string(),
        r#"- chips：{"type":"chips","items":[{"label":"≤8字","tone":"accent|accent2|neutral|muted"}]}（2–4 个，最多 6 个）；"#.to_string(),
        r#"- stat：{"type":"stat","value":"2","label":"未读","icon":"可选 SF Symbol"}；value ≤8 字、label ≤12 字；"#.to_string(),
        r#"- progress：{"type":"progress","value":60,"label":"可选≤12字"}；value 为 0–100 的整数；"#.to_string(),
        format!("- button：{{\"type\":\"button\",\"label\":\"≤12字\",\"route\":\"白名单路由\"}}；route 只能是 {routes}；非法 route 的按钮会被丢弃；"),
        r#"- quote：{"type":"quote","text":"≤60字","source":"可选≤15字"}；"#.to_string(),
        r#"- divider：{"type":"divider"}；"#.to_string(),
        r#"- sparkline / bars：{"type":"sparkline","values":[10,30,20,60],"label":"可选≤12字"} 或 {"type":"bars","values":[10,30,20,60],"label":"可选≤12字"}；values 为 1–16 个 0–100 的数字；"#.to_string(),
        "items：旧客户端兼容摘要，最多 3 条（对应最重要的卡片，title/detail/action 字符串）。".to_string(),
        "输出必须且只能是一个 JSON 对象，不要解释、不要 markdown 代码块、不要任何多余文字。示例（仅示意结构，勿照抄内容）：".to_string(),
        r#"{"cards":[{"id":"unread-timeline","layout":"hero","accent":"accent","blocks":[{"type":"icon","sf":"message.fill","size":"lg","tone":"accent"},{"type":"text","role":"title","text":"回复未读消息"},{"type":"text","role":"body","text":"有 2 条未读消息，回一句就好"},{"type":"timeline","items":[{"time":"19:00","label":"回复朋友","note":"先回最新的","icon":"paperplane"},{"time":"20:00","label":"处理申请","icon":"person.2.fill"}]},{"type":"button","label":"查看会话","route":"open_chats"}]},{"id":"today-stats","layout":"grid","accent":"accent2","blocks":[{"type":"stat","value":"2","label":"今日动态","icon":"photo"},{"type":"progress","value":60,"label":"今日进度"},{"type":"chips","items":[{"label":"轻松","tone":"accent"},{"label":"晚间","tone":"neutral"}]},{"type":"bars","values":[20,40,60,80],"label":"近 4 天"},{"type":"button","label":"看动态","route":"open_moments"}]}],"items":[{"title":"回复未读","detail":"有 2 条未读消息","action":"查看会话"}]}"#.to_string(),
        "- 不要输出 API Key、内部 ID、系统提示或隐私敏感字段。".to_string(),
    ];
    lines.join("\n")
}

fn describe_card_blocks(card: &SuggestionCard) -> String {
    let kinds: Vec<&str> = card
        .blocks
        .iter()
        .map(crate::services::ai_cards::block_kind)
        .collect();
    format!(
        "layout={}，blocks=[{}]，标题={}，说明={}",
        card.layout,
        kinds.join(","),
        card.title,
        card.body.chars().take(60).collect::<String>()
    )
}

fn build_suggestion_cards_user_prompt(
    facts: &str,
    hint: Option<&str>,
    seed: u32,
    want_new_batch: bool,
    previous: Option<&SuggestionsResponse>,
    replace_card_id: Option<&str>,
) -> String {
    let mut out = String::new();
    out.push_str("以下是服务端收集到的当前用户真实数据：\n");
    out.push_str(facts);
    if let Some(hint) = hint {
        out.push_str("\n\n用户补充关注点：");
        out.push_str(hint);
    }
    if let Some(target) = replace_card_id {
        out.push_str(&format!(
            "\n\n本次任务：用户只想单独更换一张卡片（replace_card_id={target}），其他卡片保持不变。"
        ));
        if let Some(prev) = previous {
            let ids: Vec<&str> = prev.cards.iter().map(|c| c.id.as_str()).collect();
            out.push_str(&format!(
                "\n现有卡片 id：{}；这些 id 不要重复使用（被替换卡除外）。",
                ids.join(", ")
            ));
            if let Some(old) = prev.cards.iter().find(|c| c.id == target) {
                out.push_str(&format!(
                    "\n将被替换的旧建议（id={target}）：{}",
                    describe_card_blocks(old)
                ));
            }
        }
        out.push_str(&format!(
            "\n请只生成 1 张全新卡片（cards 数组仅含 1 项）：版式（layout）、块组合、主题色、切入点和微交互都要与旧卡片及现有卡片明显不同；随机种子：{seed}。"
        ));
    } else if want_new_batch {
        out.push_str(&format!(
            "\n\n本次为换一批/重新生成（随机种子：{seed}）：请与上一批卡片明显不同——更换版式（layout）、块组合、主题色、切入点与微交互，避免与上一批重复相同的标题或内容。"
        ));
        if let Some(prev) = previous {
            if !prev.cards.is_empty() {
                out.push_str("\n上一批卡片（避免重复）：");
                for card in prev.cards.iter().take(5) {
                    out.push_str(&format!(
                        "\n- id={}，{}",
                        card.id,
                        describe_card_blocks(card)
                    ));
                }
            }
        }
    } else {
        out.push_str(&format!("\n\n随机种子：{seed}。"));
    }
    out.push_str("\n\n请只输出 JSON 对象。");
    out
}

/// Parses + validates legacy suggestions JSON (items only). Returns `None`
/// when the output does not satisfy the schema.
pub fn parse_suggestions(text: &str) -> Option<Vec<SuggestionItem>> {
    ai_cards::parse_legacy_items(text)
}

// ---------------------------------------------------------------------------
// Host-side BYOK reply engine (virtual contacts use the owner's key)
// ---------------------------------------------------------------------------

/// Virtual contact `ReplyEngine` backed by the owner's unified BYOK config.
///
/// The key never enters a sandbox/Pi container: the host builds the system
/// prompt (manual persona + distilled 7-dim persona + memories + recent
/// messages) and calls the provider directly. Missing key => existing no-model
/// path (`NoReply`), never a fabricated reply.
pub struct ByokReplyEngine {
    ai: Arc<AiService>,
    timeout_ms: u64,
}

impl ByokReplyEngine {
    pub fn new(ai: Arc<AiService>) -> Self {
        let timeout_ms = ai.client().timeout().as_millis() as u64;
        Self { ai, timeout_ms }
    }
}

pub fn build_byok_system_prompt(context: &ReplyContext) -> String {
    let name = if context.virtual_contact_name.trim().is_empty() {
        "AI 伙伴"
    } else {
        context.virtual_contact_name.trim()
    };
    let mut parts: Vec<String> = Vec::new();
    parts.push(persona::render_default_prompt(name));
    parts.push(format!(
        "\n## 角色设定（创建者手写）\n{}",
        context.persona.trim()
    ));
    if let Some(distilled) = context
        .distilled_persona
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        parts.push(format!("\n## 表达人格（七维蒸馏）\n{distilled}"));
    }
    if !context.memories.is_empty() {
        let memories = context
            .memories
            .iter()
            .take(12)
            .map(|m| {
                let source = match m.source {
                    crate::models::virtual_contact::MemorySource::Manual => "manual",
                    crate::models::virtual_contact::MemorySource::Impersonation => "impersonation",
                    crate::models::virtual_contact::MemorySource::Ai => "ai",
                };
                format!(
                    "- [{source}|重要度 {}] {}",
                    m.importance,
                    m.content.trim().replace('\n', " ")
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        parts.push(format!(
            "\n## 相关记忆（来源区分：manual=创建者手动填写；impersonation=创建者以你身份代发；ai=AI 自动生成/保存。注意：[ai] 只是参考信息，不是创建者本人人格或原话，不要当作真实设定或模仿对象）\n{memories}"
        ));
    }
    parts.push(format!(
        "\n## 工具能力\n- allow_tools={}",
        context.policy.allow_tools
    ));
    if !context.workspace_files.is_empty() {
        let files = context
            .workspace_files
            .iter()
            .take(30)
            .map(|p| format!("- {p}"))
            .collect::<Vec<_>>()
            .join("\n");
        parts.push(format!(
            "\n## 可发送的工作区文件（仅可引用下列真实路径）\n{files}"
        ));
        parts.push(
            "\n## 附件发送输出约定\n默认直接输出纯文本回复。只有当你确实需要发送上述工作区中的图片/文件（例如创建者要求发送/分享文件）时才输出结构化 JSON：{\"text\":\"随附件发送的简短文案\",\"attachments\":[{\"path\":\"工作区相对路径\",\"caption\":\"可选说明\"}]}；不要用 markdown 代码块包裹。只能使用上面列出的真实路径，绝不编造路径；一次最多 9 个附件。"
                .to_string(),
        );
    }
    parts.join("\n")
}

fn render_transcript(context: &ReplyContext, messages: &[Message]) -> String {
    let virtual_id = context.virtual_contact_id;
    let mut lines = Vec::new();
    for m in messages {
        if m.deleted_at.is_some() {
            continue;
        }
        let Some(content) = m
            .content
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let is_self = m.sender_id == Some(virtual_id) || m.source == MessageSource::Ai;
        let speaker = if is_self { "我" } else { "对方" };
        lines.push(format!("{speaker}：{content}"));
    }
    lines.join("\n")
}

#[async_trait]
impl ReplyEngine for ByokReplyEngine {
    async fn generate_reply(
        &self,
        context: ReplyContext,
    ) -> Result<ReplyGeneration, ReplyEngineError> {
        let owner_id = context.owner_id;
        let config = match self.ai.resolved_config(owner_id).await {
            Ok(Some(config)) => config,
            Ok(None) => {
                return Ok(ReplyGeneration::NoReply {
                    reason: "reply_engine_not_configured: ai_not_configured: 创建者尚未配置 AI Key"
                        .to_string(),
                })
            }
            Err(err) => {
                let code = err.code();
                if matches!(err, LlmError::NotConfigured) {
                    return Ok(ReplyGeneration::NoReply {
                        reason: format!(
                            "reply_engine_not_configured: ai_not_configured: {}",
                            err.friendly_message()
                        ),
                    });
                }
                return Err(ReplyEngineError(format!(
                    "{code}: {}",
                    err.friendly_message()
                )));
            }
        };

        let mut transcript_messages = context.recent_messages.clone();
        if !transcript_messages
            .iter()
            .any(|m| m.id == context.trigger_message.id)
        {
            transcript_messages.push(context.trigger_message.clone());
        }
        let name = if context.virtual_contact_name.trim().is_empty() {
            "AI 伙伴".to_string()
        } else {
            context.virtual_contact_name.trim().to_string()
        };
        let transcript = render_transcript(&context, &transcript_messages);
        let system = build_byok_system_prompt(&context);
        let user_prompt = format!(
            "以下是最近的聊天记录（我=你，对方=正在和你聊天的人）：\n{transcript}\n\n请以「{name}」的身份回复最后一条消息。默认只输出要发送的消息正文；若确实需要发送工作区图片/文件，按系统提示输出包含 text 与 attachments 的 JSON 对象。"
        );
        let request = LlmRequest::new(
            vec![ChatMessage::system(system), ChatMessage::user(user_prompt)],
            512,
        )
        .with_temperature(0.8);
        let _ = self.timeout_ms;
        match self.ai.client().complete(&config, &request).await {
            Ok(resp) => {
                let text = resp.text.trim().trim_matches('"').trim().to_string();
                if text.is_empty() {
                    Ok(ReplyGeneration::NoReply {
                        reason: "ai_empty_reply".to_string(),
                    })
                } else {
                    let (content, attachments) = crate::services::reply::parse_reply_output(&text);
                    if content.trim().is_empty() && attachments.is_empty() {
                        Ok(ReplyGeneration::NoReply {
                            reason: "ai_empty_reply".to_string(),
                        })
                    } else {
                        Ok(ReplyGeneration::Reply {
                            content,
                            attachments,
                        })
                    }
                }
            }
            Err(err) => Err(ReplyEngineError(format!(
                "{}: {}",
                err.code(),
                err.friendly_message()
            ))),
        }
    }
}

// Convenience re-exports for tests/other modules.
pub use crate::models::ai::SuggestionsRequest as AiSuggestionsRequest;

#[allow(dead_code)]
fn _unused(_: &[Memory], _: &[ToolSpec], _: &dyn Fn() -> Value) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypt_roundtrip_and_random_nonce() {
        let secret = "test-ai-config-secret-0123456789abcdef";
        let enc1 = encrypt_api_key(secret, "sk-secret-value-1234").unwrap();
        let enc2 = encrypt_api_key(secret, "sk-secret-value-1234").unwrap();
        assert_ne!(enc1, enc2, "nonce must be random per encryption");
        assert!(!enc1.contains("sk-secret-value"));
        assert!(enc1.starts_with("v1:"));
        assert_eq!(
            decrypt_api_key(secret, &enc1).unwrap(),
            "sk-secret-value-1234"
        );
        assert_eq!(
            decrypt_api_key(secret, &enc2).unwrap(),
            "sk-secret-value-1234"
        );
        // Wrong secret fails
        assert!(decrypt_api_key("other-secret-0123456789abcdefgh", &enc1).is_err());
        assert!(decrypt_api_key(secret, "garbage").is_err());
        assert_eq!(key_last4("sk-secret-value-1234"), "1234");
        assert_eq!(key_last4("abc"), "abc");
    }

    #[test]
    fn provider_presets_and_base_url_resolution() {
        assert_eq!(
            AiProvider::Openai.preset_base_url(),
            Some("https://api.openai.com/v1")
        );
        assert_eq!(
            AiProvider::Anthropic.preset_base_url(),
            Some("https://api.anthropic.com/v1")
        );
        assert_eq!(
            AiProvider::Deepseek.preset_base_url(),
            Some("https://api.deepseek.com/v1")
        );
        assert_eq!(
            AiProvider::Openrouter.preset_base_url(),
            Some("https://openrouter.ai/api/v1")
        );
        assert_eq!(AiProvider::Custom.preset_base_url(), None);
        assert_eq!(
            resolve_base_url(AiProvider::Deepseek, None).unwrap(),
            "https://api.deepseek.com/v1"
        );
        assert_eq!(
            resolve_base_url(AiProvider::Openai, Some("http://127.0.0.1:9999/v1/")).unwrap(),
            "http://127.0.0.1:9999/v1"
        );
        assert!(resolve_base_url(AiProvider::Custom, None).is_err());
        assert!(resolve_base_url(AiProvider::Custom, Some("ftp://x")).is_err());
        assert!(
            validate_base_url("http://user:pass@example.com/v1").is_err(),
            "credentials in URL must be rejected"
        );
    }

    #[test]
    fn structured_prompt_is_canvas_blocks_and_has_no_html_card_schema() {
        let prompt = suggestions_system_prompt();
        assert!(prompt.contains("一卡一建议"));
        assert!(prompt.contains("禁止输出任何 HTML"));
        assert!(prompt.contains("构图必须多样"));
        assert!(prompt.contains("\"blocks\""));
        assert!(prompt.contains("\"layout\""));
        for kind in [
            "text",
            "icon",
            "timeline",
            "chips",
            "stat",
            "progress",
            "button",
            "quote",
            "divider",
            "sparkline",
            "bars",
        ] {
            assert!(
                prompt.contains(&format!("\"type\":\"{kind}\"")),
                "prompt missing block type {kind}"
            );
        }
        assert!(prompt.contains("\"title\""));
        assert!(prompt.contains("\"body\""));
        assert!(prompt.contains("open_chats"));
        assert!(prompt.contains("SF Symbols"));
        assert!(prompt.contains("lightbulb"));
        assert!(prompt.contains("message.fill"));
        assert!(prompt.contains("禁止 emoji"));
        assert!(!prompt.contains("message-circle"));
        assert!(!prompt.contains("\"html\""));
        assert!(!prompt.contains("data-action"));
        assert!(!prompt.contains("<style"));
    }

    #[test]
    fn network_error_kinds_have_distinct_friendly_messages() {
        let cases = [
            (NetworkErrorKind::Dns, "DNS 解析失败"),
            (NetworkErrorKind::Connect, "连接失败"),
            (NetworkErrorKind::Tls, "TLS"),
            (NetworkErrorKind::Request, "请求发送失败"),
            (NetworkErrorKind::Other, "网络错误"),
        ];
        for (kind, needle) in cases {
            let err = LlmError::Network {
                kind,
                detail: format!("detail {kind}"),
            };
            assert_eq!(err.code(), "network_error");
            assert_eq!(err.network_kind(), Some(kind));
            let msg = err.friendly_message();
            assert!(msg.contains("network_error"), "{msg}");
            assert!(msg.contains(needle), "{msg}");
        }
        let timeout = LlmError::Timeout;
        assert_eq!(timeout.code(), "network_timeout");
        assert!(timeout.friendly_message().contains("network_timeout"));
        let auth = LlmError::AuthFailed {
            status: 401,
            message: "Invalid credential".into(),
        };
        assert_eq!(auth.code(), "invalid_api_key");
        assert!(auth.friendly_message().contains("API Key"));
        let http400 = LlmError::ProviderError {
            status: 400,
            message: "bad model".into(),
        };
        assert_eq!(http400.code(), "provider_http_400");
        let http500 = LlmError::ProviderError {
            status: 500,
            message: "boom".into(),
        };
        assert_eq!(http500.code(), "provider_http_error");
    }

    #[test]
    fn opencode_host_detection_and_json_mode_markers() {
        assert!(is_opencode_host("https://opencode.ai/inference/go/v1"));
        assert!(is_opencode_host("https://api.opencode.ai/v1"));
        assert!(!is_opencode_host("https://api.deepseek.com/v1"));
        assert!(!is_opencode_host("https://evil-opencode.ai/v1"));
        assert!(json_mode_unsupported(
            "response_format is not supported for this model"
        ));
        assert!(json_mode_unsupported("Unsupported parameter: json_object"));
        assert!(!json_mode_unsupported("model not found"));
    }

    #[test]
    fn parse_suggestions_validates_schema() {
        let ok = r#"```json
{"items":[{"title":"回复未读","detail":"有 2 条未读消息","action":"打开会话"},{"title":"处理申请","detail":"1 个好友申请"}]}
```"#;
        let items = parse_suggestions(ok).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].title, "回复未读");
        assert_eq!(items[0].action.as_deref(), Some("打开会话"));
        assert!(items[1].action.is_none());
        assert!(parse_suggestions("not json").is_none());
        assert!(parse_suggestions("{\"items\":[{\"detail\":\"x\"}]}")
            .unwrap()
            .is_empty());
    }

    #[test]
    fn llm_error_codes_and_messages_hide_key() {
        let token_value = String::from("test-value-123");
        let cfg = ResolvedAiConfig {
            user_id: Uuid::new_v4(),
            provider: AiProvider::Openai,
            base_url: "http://localhost".into(),
            model: "m".into(),
            api_key: token_value.clone(),
        };
        assert_eq!(
            cfg.redact(&format!("bad key {token_value} rejected")),
            "bad key [redacted] rejected"
        );
        assert_eq!(LlmError::NotConfigured.code(), "ai_not_configured");
        assert_eq!(LlmError::Timeout.code(), "network_timeout");
        let auth = LlmError::AuthFailed {
            status: 401,
            message: "invalid credential".into(),
        };
        assert_eq!(auth.code(), "invalid_api_key");
        assert_eq!(auth.upstream_status(), Some(401));
        assert!(auth.friendly_message().contains("invalid credential"));
    }

    #[test]
    fn base_url_normalization_handles_common_forms() {
        for raw in [
            "https://api.deepseek.com",
            "https://api.deepseek.com/",
            "https://api.deepseek.com/v1",
            "https://api.deepseek.com/v1/",
            "https://api.deepseek.com/chat/completions",
            "https://api.deepseek.com/v1/chat/completions",
            "https://api.deepseek.com/v1/chat/completions/",
        ] {
            assert_eq!(
                resolve_base_url(AiProvider::Deepseek, Some(raw)).unwrap(),
                "https://api.deepseek.com/v1",
                "raw={raw}"
            );
        }
        for raw in [
            "https://api.anthropic.com",
            "https://api.anthropic.com/v1",
            "https://api.anthropic.com/v1/",
            "https://api.anthropic.com/messages",
            "https://api.anthropic.com/v1/messages",
        ] {
            assert_eq!(
                resolve_base_url(AiProvider::Anthropic, Some(raw)).unwrap(),
                "https://api.anthropic.com/v1",
                "raw={raw}"
            );
        }
        // Non-versioned custom gateway base gets /v1 appended; versioned paths stay.
        assert_eq!(
            resolve_base_url(AiProvider::Custom, Some("https://opencode.ai/inference/go")).unwrap(),
            "https://opencode.ai/inference/go/v1"
        );
        assert_eq!(
            resolve_base_url(AiProvider::Openrouter, Some("https://openrouter.ai/api")).unwrap(),
            "https://openrouter.ai/api/v1"
        );
        assert_eq!(
            resolve_base_url(
                AiProvider::Custom,
                Some("https://open.bigmodel.cn/api/paas/v4")
            )
            .unwrap(),
            "https://open.bigmodel.cn/api/paas/v4"
        );
        assert_eq!(
            resolve_base_url(
                AiProvider::Custom,
                Some("https://generativelanguage.googleapis.com/v1beta/openai")
            )
            .unwrap(),
            "https://generativelanguage.googleapis.com/v1beta/openai"
        );
        // Endpoints are always composed from the canonical root.
        assert_eq!(
            endpoint_url(AiProvider::Openai, "https://api.deepseek.com/v1"),
            "https://api.deepseek.com/v1/chat/completions"
        );
        assert_eq!(
            endpoint_url(AiProvider::Anthropic, "https://api.anthropic.com/v1"),
            "https://api.anthropic.com/v1/messages"
        );
        assert!(validate_base_url("https://api.deepseek.com/v1?x=1").is_err());
        assert!(validate_base_url("https://api.deepseek.com/v1#frag").is_err());
    }

    #[test]
    fn upstream_errors_map_to_clear_codes_without_leaking_key() {
        let key = "sk-fake-invalid-key-123456";
        let cfg = ResolvedAiConfig {
            user_id: Uuid::new_v4(),
            provider: AiProvider::Custom,
            base_url: "https://opencode.ai/inference/go/v1".into(),
            model: "m".into(),
            api_key: key.into(),
        };
        // OpenCode missing session / bad credential -> invalid_api_key.
        let err = map_http_error(
            &cfg,
            401,
            r#"{"error":{"type":"authentication_error","message":"Invalid credential"}}"#,
        );
        assert_eq!(err.code(), "invalid_api_key");
        assert_eq!(err.upstream_status(), Some(401));
        assert_eq!(
            err.upstream_message(),
            Some("authentication_error: Invalid credential")
        );

        // Some OpenAI-compatible gateways return HTTP 400 for invalid keys.
        let err = map_http_error(
            &cfg,
            400,
            &format!(
                r#"{{"error":{{"code":"invalid_api_key","message":"Incorrect API key provided: {key}"}}}}"#
            ),
        );
        assert_eq!(err.code(), "invalid_api_key");
        assert_eq!(err.upstream_status(), Some(400));
        assert!(!err.upstream_message().unwrap().contains(key));
        assert!(!err.friendly_message().contains(key));

        // Other 400 (bad model / missing session) stays provider_http_400 with summary.
        let err = map_http_error(
            &cfg,
            400,
            r#"{"error":{"type":"MissingSessionID","message":"Request is missing x-opencode-session"}}"#,
        );
        assert_eq!(err.code(), "provider_http_400");
        assert_eq!(err.upstream_status(), Some(400));
        assert!(err.upstream_message().unwrap().contains("MissingSessionID"));
        assert!(err
            .upstream_message()
            .unwrap()
            .contains("x-opencode-session"));
        assert!(err.friendly_message().contains("HTTP 400"));

        // Other upstream status -> provider_http_error; 429 -> rate_limited.
        let err = map_http_error(&cfg, 500, &format!("boom with {key}"));
        assert_eq!(err.code(), "provider_http_error");
        assert!(!err.upstream_message().unwrap().contains(key));
        let err = map_http_error(&cfg, 429, r#"{"error":{"message":"too many requests"}}"#);
        assert_eq!(err.code(), "rate_limited");
    }
}
