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
/// Backward compatible: legacy `{refresh, context}` still works. New fields:
/// - `mode`: `default` | `refresh` | `replace`
/// - `replace_card_id`: card id to replace when `mode=replace`
/// - `hint`: optional user hint (alias of legacy `context`, `hint` wins)
///
/// Personal data (unread counts, today's moments, friend count, pending friend
/// requests, virtual contact state, date/time) is always collected server-side.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct SuggestionsRequest {
    #[serde(default)]
    pub refresh: Option<bool>,
    #[serde(default)]
    pub context: Option<String>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub replace_card_id: Option<String>,
    #[serde(default)]
    pub hint: Option<String>,
}

/// Optional call-to-action on a structured suggestion card. `route` is one of
/// the client's allow-listed in-app routes (open_chats/... or zk://...).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SuggestionAction {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
}

/// One structured suggestion card (one card = one simple, actionable
/// suggestion). The client renders `title`/`body`/`icon`/`accent`/`action`
/// with native Compose + Mochi components; the server never returns AI-authored
/// HTML/CSS/JS/SVG (the former free-form HTML card path was removed).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SuggestionCard {
    pub id: String,
    /// Short heading (<= 30 chars; prompt asks <= 14).
    pub title: String,
    /// Concise 1-2 sentence suggestion (<= 160 chars; prompt asks <= 60).
    pub body: String,
    /// Optional Lucide/Mochi icon name (kebab-case) or a single emoji.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Optional theme accent token: `accent` | `accent2` | `neutral`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<SuggestionAction>,
    pub created_at: DateTime<Utc>,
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
    /// True when no AI content could be produced (never fabricates items/cards).
    pub degraded: bool,
    /// Legacy client compatibility summary (<= 3 items).
    pub items: Vec<SuggestionItem>,
    /// Free-form AI cards (normally 3-5); empty on degraded/error.
    pub cards: Vec<SuggestionCard>,
    pub generated_at: DateTime<Utc>,
    pub cached: bool,
    /// Set only when a single card replace succeeded.
    #[serde(default)]
    pub replaced_card_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}
