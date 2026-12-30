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

/// One block on a canvas-style suggestion card. Every block is rendered
/// natively by the client with Compose + Mochi components / SF Symbols; the
/// server never returns HTML/CSS/JS or emoji.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SuggestionBlock {
    /// Text block (`role`: title | subtitle | body | caption; `align`: start |
    /// center | end; `span`: 1..=3 grid columns; `size`: sm | md | lg).
    Text {
        role: String,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        align: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<u8>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        size: Option<String>,
    },
    /// SF Symbol icon (`sf` is always from `SF_SYMBOL_ICONS`; `tone`: accent |
    /// muted; `size`: sm | md | lg).
    Icon {
        sf: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        size: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tone: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        align: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<u8>,
    },
    /// Vertical timeline (`items` ≤6). Item `icon` is from `SF_SYMBOL_ICONS`.
    Timeline {
        items: Vec<SuggestionTimelineItem>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        align: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<u8>,
    },
    /// Row of chips (`items` ≤6).
    Chips {
        items: Vec<SuggestionChip>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        align: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<u8>,
    },
    /// Big metric (`value` + `label`, optional whitelisted `icon`).
    Stat {
        value: String,
        label: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        align: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<u8>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        size: Option<String>,
    },
    /// Progress bar (`value` 0..=100).
    Progress {
        value: u8,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        align: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<u8>,
    },
    /// Call-to-action button (`route` is always a client allow-listed route).
    Button {
        label: String,
        route: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        align: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<u8>,
    },
    /// Highlighted quotation.
    Quote {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        align: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<u8>,
    },
    /// Thin visual divider.
    Divider {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<u8>,
    },
    /// Trend sparkline (`values` 0..=100, ≤16 points, optional `label`).
    Sparkline {
        values: Vec<u8>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        align: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<u8>,
    },
    /// Mini bar chart (`values` 0..=100, ≤16 bars, optional `label`).
    Bars {
        values: Vec<u8>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        align: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<u8>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SuggestionTimelineItem {
    pub time: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SuggestionChip {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<String>,
}

/// One canvas-style suggestion card (one card = one suggestion). The model
/// composes `blocks` freely on the card canvas (`layout`: stack | row | grid |
/// hero; `height` optional dp hint) and the client renders every block with
/// native Compose + Mochi components / SF Symbols — never AI-authored
/// HTML/CSS/JS or emoji.
///
/// `title`/`body`/`icon`/`action` remain as a derived legacy summary so older
/// clients keep rendering a simple row; new clients should read `blocks`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SuggestionCard {
    pub id: String,
    /// Canvas layout hint: `stack` | `row` | `grid` | `hero`.
    pub layout: String,
    /// Ordered blocks composing the card canvas (1..=12).
    pub blocks: Vec<SuggestionBlock>,
    /// Optional theme accent token: `accent` | `accent2` | `neutral`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
    /// Optional card height hint in dp (clamped to 96..=420).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// Legacy flattened summary derived from `blocks` (short heading).
    pub title: String,
    /// Legacy flattened summary derived from `blocks` (concise detail).
    pub body: String,
    /// Legacy flattened summary (first whitelisted icon in `blocks`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Legacy flattened summary (first button block in `blocks`).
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
