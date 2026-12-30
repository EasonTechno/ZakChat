//! Structured AI suggestion cards: validation + parsing.
//!
//! Owner decision (2026-12-29): AI suggestions are **structured, simple
//! suggestions rendered by the client with native Compose + Mochi components**
//! (one card = one suggestion). The server never asks the model for HTML/CSS/
//! JS/SVG and never returns AI-authored markup, so there is no HTML sanitizer
//! attack surface (the earlier free-form HTML card path was removed entirely).
//!
//! The parser is still defensive: it validates/clamps `id`, `title`, `body`,
//! `icon`, `accent` and `action.route`, drops invalid cards, keeps legacy
//! `items` compatibility, and returns `None` when nothing valid remains so the
//! caller retries / degrades without fabricating content.

use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::models::ai::{SuggestionAction, SuggestionCard, SuggestionItem};
use crate::models::persona;

pub const MAX_CARDS: usize = 5;
pub const MAX_ITEMS: usize = 3;
pub const MAX_TITLE_CHARS: usize = 30;
pub const MAX_BODY_CHARS: usize = 160;
pub const MAX_ID_CHARS: usize = 64;
pub const MAX_ACTION_LABEL_CHARS: usize = 20;

/// Accent tokens the client maps to theme colors; unknown values are dropped.
pub const ALLOWED_ACCENTS: &[&str] = &["accent", "accent2", "neutral"];

/// SF Symbols allow-list for card `icon` (owner 2026-12-29: iOS app uses native
/// SF Symbols; no emoji, no Lucide names, no HTML). The client maps these names
/// to `UIImage(systemName:)`; unknown/empty icons are omitted.
pub const SF_SYMBOL_ICONS: &[&str] = &[
    "lightbulb",
    "clock",
    "calendar",
    "checkmark.circle",
    "message.fill",
    "person.2.fill",
    "chart.bar.fill",
    "sparkles",
    "bell",
    "location.fill",
    "heart",
    "star",
    "flag",
    "list.bullet",
    "paperplane",
    "envelope",
    "bubble.left.and.bubble.right",
    "book",
    "cart",
    "creditcard",
    "gift",
    "camera",
    "photo",
    "music.note",
    "play.circle",
    "shield",
    "gearshape",
    "house",
    "magnifyingglass",
    // Common additional SF Symbols (also valid SF Symbols names).
    "checkmark.seal",
    "exclamationmark.circle",
    "info.circle",
    "questionmark.circle",
    "arrow.right",
    "plus.circle",
    "phone.fill",
    "video.fill",
    "folder.fill",
    "doc.text.fill",
    "link",
    "tag.fill",
    "sun.max.fill",
    "moon.fill",
    "cloud.fill",
    "map.fill",
    "pencil",
    "trash",
    "lock.fill",
    "key.fill",
    "wifi",
    "megaphone.fill",
    "person.fill",
    "message.badge.fill",
    "bell.badge.fill",
];

/// Client allow-listed routes / actions for card CTA buttons.
pub const ALLOWED_ROUTES: &[&str] = &[
    "open_chats",
    "chats",
    "zk://chats",
    "zk://chat",
    "zk://messages",
    "zk://home/chats",
    "open_contacts",
    "contacts",
    "zk://contacts",
    "zk://home/contacts",
    "open_moments",
    "moments",
    "zk://moments",
    "zk://home/moments",
    "open_me",
    "me",
    "zk://me",
    "zk://profile",
    "zk://home/me",
    "compose_moment",
    "new_moment",
    "zk://moments/compose",
    "zk://compose",
    "open_ai_settings",
    "ai_settings",
    "zk://settings/ai",
    "open_notifications",
    "notifications",
    "zk://settings/notifications",
    "open_appearance",
    "appearance",
    "zk://settings/appearance",
    "open_about",
    "about",
    "zk://settings/about",
    "open_storage",
    "storage",
    "zk://settings/storage",
    "refresh_suggestions",
    "refresh",
    "zk://refresh",
    "zk://suggestions/refresh",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedSuggestions {
    pub cards: Vec<SuggestionCard>,
    pub items: Vec<SuggestionItem>,
}

fn clean_text(raw: &str, max_chars: usize) -> Option<String> {
    let mut out = String::new();
    let mut last_space = false;
    for ch in raw.trim().chars() {
        let c = if ch == '\u{0}' || ch.is_control() {
            ' '
        } else {
            ch
        };
        if c.is_whitespace() {
            if !last_space && !out.is_empty() {
                out.push(' ');
            }
            last_space = true;
        } else {
            out.push(c);
            last_space = false;
        }
        if out.chars().count() >= max_chars {
            break;
        }
    }
    let trimmed = out.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

fn normalize_id(raw: &str, used: &mut Vec<String>) -> String {
    let mut id = String::new();
    for ch in raw.trim().to_ascii_lowercase().chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            id.push(ch);
        } else {
            id.push('-');
        }
    }
    while id.contains("--") {
        id = id.replace("--", "-");
    }
    let id = id.trim_matches(['-', '_']).to_string();
    let mut id = if id.is_empty() {
        "card".to_string()
    } else {
        id.chars().take(MAX_ID_CHARS - 8).collect::<String>()
    };
    if !id
        .chars()
        .next()
        .map(|c| c.is_ascii_alphanumeric())
        .unwrap_or(false)
    {
        id = format!("card-{id}");
    }
    let base = id.clone();
    let mut suffix = 2;
    while used.contains(&id) {
        id = format!(
            "{}-{suffix}",
            base.chars().take(MAX_ID_CHARS - 8).collect::<String>()
        );
        suffix += 1;
    }
    used.push(id.clone());
    id
}

/// Icon: must be an SF Symbol name from [`SF_SYMBOL_ICONS`] (case-insensitive
/// trim, e.g. `message.fill`). Emoji, Lucide names, HTML/URLs and unknown names
/// are rejected (`None` → omit `icon`).
pub fn sanitize_icon(raw: &str) -> Option<String> {
    let normalized = raw.trim().to_ascii_lowercase();
    if normalized.is_empty() || normalized.len() > 64 {
        return None;
    }
    SF_SYMBOL_ICONS
        .iter()
        .find(|name| **name == normalized)
        .map(|name| (*name).to_string())
}

pub fn sanitize_accent(raw: &str) -> Option<String> {
    let v = raw.trim().to_ascii_lowercase();
    let mapped = match v.as_str() {
        "accent" | "primary" | "default" => "accent",
        "accent2" | "accent-2" | "secondary" => "accent2",
        "neutral" | "muted" | "surface" => "neutral",
        _ => return None,
    };
    ALLOWED_ACCENTS
        .contains(&mapped)
        .then(|| mapped.to_string())
}

pub fn sanitize_route(raw: &str) -> Option<&'static str> {
    let normalized = raw.trim().to_ascii_lowercase();
    let normalized = normalized.trim_end_matches('/');
    ALLOWED_ROUTES.iter().find(|r| **r == normalized).copied()
}

fn parse_action(value: &Value) -> Option<SuggestionAction> {
    match value {
        Value::String(s) => {
            let label = clean_text(s, MAX_ACTION_LABEL_CHARS)?;
            Some(SuggestionAction { label, route: None })
        }
        Value::Object(map) => {
            let raw_label = map
                .get("label")
                .or_else(|| map.get("title"))
                .and_then(Value::as_str)?;
            let label = clean_text(raw_label, MAX_ACTION_LABEL_CHARS)?;
            let route = map
                .get("route")
                .or_else(|| map.get("action"))
                .and_then(Value::as_str)
                .and_then(sanitize_route)
                .map(str::to_string);
            Some(SuggestionAction { label, route })
        }
        _ => None,
    }
}

fn sanitize_card_value(
    value: &Value,
    used_ids: &mut Vec<String>,
    now: DateTime<Utc>,
) -> Option<SuggestionCard> {
    let obj = value.as_object()?;
    let title = obj
        .get("title")
        .or_else(|| obj.get("heading"))
        .and_then(Value::as_str)
        .and_then(|s| clean_text(s, MAX_TITLE_CHARS))?;
    let body = obj
        .get("body")
        .or_else(|| obj.get("detail"))
        .or_else(|| obj.get("description"))
        .and_then(Value::as_str)
        .and_then(|s| clean_text(s, MAX_BODY_CHARS))?;
    let raw_id = obj.get("id").and_then(Value::as_str).unwrap_or("");
    let id = normalize_id(raw_id, used_ids);
    let icon = obj
        .get("icon")
        .and_then(Value::as_str)
        .and_then(sanitize_icon);
    let accent = obj
        .get("accent")
        .and_then(Value::as_str)
        .and_then(sanitize_accent);
    let action = obj.get("action").and_then(parse_action);
    Some(SuggestionCard {
        id,
        title,
        body,
        icon,
        accent,
        action,
        created_at: now,
    })
}

fn parse_items_from(parsed: &Value) -> Vec<SuggestionItem> {
    let Some(items) = parsed.get("items").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in items.iter().take(MAX_ITEMS) {
        let Some(title) = item
            .get("title")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let detail = item
            .get("detail")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("");
        let action = item
            .get("action")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(80).collect::<String>());
        out.push(SuggestionItem {
            title: title.chars().take(60).collect(),
            detail: detail.chars().take(200).collect(),
            action,
        });
    }
    out
}

pub fn derive_item(card: &SuggestionCard) -> SuggestionItem {
    SuggestionItem {
        title: card.title.chars().take(60).collect(),
        detail: card.body.chars().take(200).collect(),
        action: card
            .action
            .as_ref()
            .map(|a| a.label.chars().take(80).collect()),
    }
}

/// Parses + validates structured model output. Returns `None` when neither a
/// valid card nor a legacy item exists (caller retries / degrades; never
/// fabricates content).
pub fn parse_ai_output(text: &str, now: DateTime<Utc>) -> Option<ParsedSuggestions> {
    let parsed = persona::extract_json_object(text)?;
    let mut used_ids: Vec<String> = Vec::new();
    let mut cards: Vec<SuggestionCard> = Vec::new();
    if let Some(raw_cards) = parsed.get("cards").and_then(Value::as_array) {
        for raw in raw_cards {
            if cards.len() >= MAX_CARDS {
                break;
            }
            if let Some(card) = sanitize_card_value(raw, &mut used_ids, now) {
                cards.push(card);
            }
        }
    }
    let mut items = parse_items_from(&parsed);
    items.truncate(MAX_ITEMS);
    if items.is_empty() && !cards.is_empty() {
        items = cards.iter().take(MAX_ITEMS).map(derive_item).collect();
    }
    if cards.is_empty() && items.is_empty() {
        return None;
    }
    Some(ParsedSuggestions { cards, items })
}

/// Parses the first valid card from a single-card replace response.
pub fn parse_ai_single_card(text: &str, now: DateTime<Utc>) -> Option<SuggestionCard> {
    let parsed = persona::extract_json_object(text)?;
    let raw_cards = parsed.get("cards").and_then(Value::as_array);
    let mut used_ids = Vec::new();
    if let Some(raw_cards) = raw_cards {
        for raw in raw_cards {
            if let Some(card) = sanitize_card_value(raw, &mut used_ids, now) {
                return Some(card);
            }
        }
        return None;
    }
    // Also accept a bare single card object (no `cards` wrapper).
    sanitize_card_value(&parsed, &mut used_ids, now)
}

/// Legacy parser kept for tests/back-compat: extracts only `items`.
pub fn parse_legacy_items(text: &str) -> Option<Vec<SuggestionItem>> {
    let parsed = persona::extract_json_object(text)?;
    parsed.get("items")?.as_array()?;
    Some(parse_items_from(&parsed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn now() -> DateTime<Utc> {
        Utc::now()
    }

    #[test]
    fn parses_structured_cards_and_derives_items() {
        let out = json!({
            "cards": [
                {
                    "id": "Unread Focus!",
                    "title": "回复未读消息",
                    "body": "有 2 条未读消息，回一句就好",
                    "icon": "message.fill",
                    "accent": "accent",
                    "action": {"label": "查看会话", "route": "open_chats"},
                    "html": "<script>alert(1)</script>",
                    "height": 999
                },
                {
                    "id": "unread-focus",
                    "title": "处理好友申请",
                    "body": "有 1 个好友申请等待处理",
                    "icon": "flag",
                    "accent": "secondary",
                    "action": "打开"
                },
                {
                    "id": "bad",
                    "title": "  ",
                    "body": "缺少标题会被丢弃"
                }
            ]
        });
        let parsed = parse_ai_output(&out.to_string(), now()).unwrap();
        assert_eq!(parsed.cards.len(), 2);
        assert_eq!(parsed.cards[0].id, "unread-focus");
        assert_eq!(parsed.cards[1].id, "unread-focus-2");
        assert_eq!(parsed.cards[0].title, "回复未读消息");
        assert_eq!(parsed.cards[0].body, "有 2 条未读消息，回一句就好");
        assert_eq!(parsed.cards[0].icon.as_deref(), Some("message.fill"));
        assert_eq!(parsed.cards[0].accent.as_deref(), Some("accent"));
        assert_eq!(
            parsed.cards[0].action,
            Some(SuggestionAction {
                label: "查看会话".into(),
                route: Some("open_chats".into())
            })
        );
        assert_eq!(parsed.cards[1].icon.as_deref(), Some("flag"));
        assert_eq!(parsed.cards[1].accent.as_deref(), Some("accent2"));
        assert_eq!(parsed.cards[1].action.as_ref().unwrap().label, "打开");
        assert!(parsed.cards[1].action.as_ref().unwrap().route.is_none());
        assert!(parsed.cards[0].created_at <= now());
        // No HTML field exists on structured cards (owner pivot).
        let serialized = serde_json::to_value(&parsed.cards[0]).unwrap();
        assert!(serialized.get("html").is_none());
        assert!(serialized.get("height").is_none());
        assert_eq!(parsed.items.len(), 2);
        assert_eq!(parsed.items[0].title, "回复未读消息");
        assert_eq!(parsed.items[0].action.as_deref(), Some("查看会话"));
    }

    #[test]
    fn clamps_fields_and_rejects_bad_icons_accents_routes() {
        let long_title = "标".repeat(50);
        let long_body = "文".repeat(300);
        let out = json!({
            "cards": [
                {"title": long_title, "body": long_body, "icon": "👋", "accent": "rainbow", "action": {"label": "打开", "route": "javascript:alert(1)"}}
            ]
        });
        let parsed = parse_ai_output(&out.to_string(), now()).unwrap();
        let card = &parsed.cards[0];
        assert_eq!(card.title.chars().count(), MAX_TITLE_CHARS);
        assert_eq!(card.body.chars().count(), MAX_BODY_CHARS);
        assert!(card.icon.is_none());
        assert!(card.accent.is_none());
        let action = card.action.as_ref().unwrap();
        assert_eq!(action.label, "打开");
        assert!(action.route.is_none());
        // Invalid / missing body or title cards are skipped.
        let bad = json!({"cards": [{"id": "x", "title": "只有标题"}, {"id": "y", "body": "只有正文"}, {"id": "z", "title": "ok", "body": "ok"}]});
        let parsed = parse_ai_output(&bad.to_string(), now()).unwrap();
        assert_eq!(parsed.cards.len(), 1);
        assert_eq!(parsed.cards[0].id, "z");
    }

    #[test]
    fn all_unknown_routes_and_duplicate_ids_are_handled() {
        for allowed in [
            "open_chats",
            "open_moments",
            "open_ai_settings",
            "refresh_suggestions",
            "zk://chats",
            "zk://settings/ai",
        ] {
            assert_eq!(sanitize_route(allowed), Some(allowed));
        }
        assert!(sanitize_route("javascript:alert(1)").is_none());
        assert!(sanitize_route("open_nuke").is_none());
        assert_eq!(sanitize_accent("primary"), Some("accent".into()));
        assert!(sanitize_accent("hotpink").is_none());
        assert_eq!(sanitize_icon("Bell"), Some("bell".into()));
        assert_eq!(sanitize_icon("message.fill"), Some("message.fill".into()));
        // emoji / Lucide names / HTML / unknown names are rejected (no icon).
        assert!(sanitize_icon("✨").is_none());
        assert!(sanitize_icon("👋").is_none());
        assert!(sanitize_icon("message-circle").is_none());
        assert!(sanitize_icon("<script>").is_none());
        assert!(sanitize_icon("").is_none());
        assert!(sanitize_icon("lightbulb.fill").is_none());
        assert!(SF_SYMBOL_ICONS.contains(&"lightbulb"));
        assert!(SF_SYMBOL_ICONS.contains(&"bubble.left.and.bubble.right"));
        assert!(!SF_SYMBOL_ICONS.contains(&"message-circle"));
    }

    #[test]
    fn legacy_items_still_parse_and_all_invalid_returns_none() {
        let legacy = r#"{"items":[{"title":"回复未读","detail":"有 2 条","action":"打开会话"}]}"#;
        let parsed = parse_ai_output(legacy, now()).unwrap();
        assert!(parsed.cards.is_empty());
        assert_eq!(parsed.items.len(), 1);
        assert!(parse_legacy_items(legacy).is_some());
        assert!(parse_ai_output("not json", now()).is_none());
        assert!(parse_ai_output(r#"{"cards":[{"id":"x"}]}"#, now()).is_none());
        assert!(parse_ai_output("{}", now()).is_none());
    }

    #[test]
    fn single_card_replace_parses_structured_card() {
        let out = json!({"cards":[{"id":"new","title":"换个建议","body":"试试给朋友点个赞","icon":"heart","accent":"accent2","action":{"label":"去朋友圈","route":"open_moments"}}]});
        let card = parse_ai_single_card(&out.to_string(), now()).unwrap();
        assert_eq!(card.id, "new");
        assert_eq!(card.title, "换个建议");
        assert_eq!(card.body, "试试给朋友点个赞");
        assert_eq!(card.icon.as_deref(), Some("heart"));
        assert_eq!(
            card.action.as_ref().unwrap().route.as_deref(),
            Some("open_moments")
        );
        // Bare card object is accepted too.
        let bare = json!({"title":"单卡","body":"直接返回一个卡片对象"});
        assert!(parse_ai_single_card(&bare.to_string(), now()).is_some());
        assert!(parse_ai_single_card("nope", now()).is_none());
    }

    #[test]
    fn at_most_five_cards() {
        let cards: Vec<Value> = (0..8)
            .map(|i| json!({"id": format!("c{i}"), "title": format!("建议{i}"), "body": "做一件小事"}))
            .collect();
        let parsed = parse_ai_output(&json!({"cards": cards}).to_string(), now()).unwrap();
        assert_eq!(parsed.cards.len(), MAX_CARDS);
    }
}
