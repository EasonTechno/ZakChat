//! BYOK (bring-your-own-key) AI configuration models + AI suggestion DTOs.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

/// Row of `user_ai_settings` (one per real user; shared by smart suggestions,
/// virtual contact replies and persona distillation).
#[derive(Debug, Clone, FromRow)]
pub struct UserAiSetting {
    pub user_id: Uuid,
    pub provider: String,
    pub base_url: Option<String>,
    pub model: String,
    /// AES-256-GCM ciphertext (`v1:<base64(nonce)>:<base64(ciphertext+tag)>`).
    pub api_key_encrypted: String,
    pub api_key_last4: String,
    pub key_version: i16,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// `GET /api/v1/me/ai-config` — never contains the plaintext key.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AiConfigView {
    pub configured: bool,
    pub provider: Option<String>,
    pub base_url: Option<String>,
    pub model: Option<String>,
    pub has_key: bool,
    pub api_key_last4: Option<String>,
    pub updated_at: Option<DateTime<Utc>>,
}

impl AiConfigView {
    pub fn empty() -> Self {
        Self {
            configured: false,
            provider: None,
            base_url: None,
            model: None,
            has_key: false,
            api_key_last4: None,
            updated_at: None,
        }
    }

    pub fn from_setting(row: &UserAiSetting) -> Self {
        Self {
            configured: true,
            provider: Some(row.provider.clone()),
            base_url: row.base_url.clone(),
            model: Some(row.model.clone()),
            has_key: true,
            api_key_last4: Some(row.api_key_last4.clone()),
            updated_at: Some(row.updated_at),
        }
    }
}

/// `PUT /api/v1/me/ai-config` (api_key optional: omitted/empty keeps old key).
#[derive(Debug, Clone, Deserialize)]
pub struct PutAiConfigRequest {
    pub provider: String,
    #[serde(default)]
    pub base_url: Option<String>,
    pub model: String,
    #[serde(default)]
    pub api_key: Option<String>,
}

/// `POST /api/v1/me/ai-config/test` result: never leaks the key.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiConfigTestResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Upstream HTTP status when the provider returned an error response.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upstream_status: Option<u16>,
    /// Sanitized upstream error summary (API key redacted, bounded length).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upstream_message: Option<String>,
}

/// `POST /api/v1/ai/suggestions` body.
///
/// Only an optional user hint (`context`, capped) and `refresh` are accepted;
/// personal data (unread messages, today's moments, pending friend requests,
/// virtual contact state) is always collected server-side.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct SuggestionsRequest {
    #[serde(default)]
    pub refresh: Option<bool>,
    #[serde(default)]
    pub context: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SuggestionItem {
    pub title: String,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuggestionsResponse {
    /// `ok` | `ai_not_configured` | `ai_error`
    pub status: String,
    /// True when no AI content could be produced (never fabricates items).
    pub degraded: bool,
    pub items: Vec<SuggestionItem>,
    pub generated_at: DateTime<Utc>,
    pub cached: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}
