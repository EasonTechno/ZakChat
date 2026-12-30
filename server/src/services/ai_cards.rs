//! Structured AI suggestion cards: canvas-style block composition parser.
//!
//! Owner decision (2026-12-30, mochi canvas): each suggestion card is a small
//! **canvas** — the model freely composes typed blocks (`text`, `icon`,
//! `timeline`, `chips`, `stat`, `progress`, `button`, `quote`, `divider`,
//! `sparkline`, `bars`) with layout hints (`layout`, `align`, `span`, `size`)
//! and the client renders them with native Compose + Mochi components / SF
//! Symbols. The server never asks for or returns HTML/CSS/JS/emoji.
//!
//! The parser is defensive: it validates/clamps `id`, `layout`, `blocks`,
//! `accent`, `height`, drops invalid blocks/cards, derives the legacy
//! `title`/`body`/`icon`/`action` summary + `items` compatibility, and converts
//! legacy `{title, body, icon, action}` cards into blocks so older callers keep
//! working. Returns `None` when nothing valid remains.

use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::models::ai::{
    SuggestionAction, SuggestionBlock, SuggestionCard, SuggestionChip, SuggestionItem,
    SuggestionTimelineItem,
};
use crate::models::persona;

pub const MAX_CARDS: usize = 5;
pub const MAX_ITEMS: usize = 3;
/// Hard cap on blocks per card canvas.
pub const MAX_BLOCKS: usize = 12;
pub const MAX_TIMELINE_ITEMS: usize = 6;
pub const MAX_CHIPS: usize = 6;
pub const MAX_CHART_VALUES: usize = 16;
pub const MAX_TITLE_CHARS: usize = 30;
pub const MAX_SUBTITLE_CHARS: usize = 40;
pub const MAX_BODY_CHARS: usize = 160;
pub const MAX_CAPTION_CHARS: usize = 80;
pub const MAX_ID_CHARS: usize = 64;
pub const MAX_ACTION_LABEL_CHARS: usize = 20;
pub const MAX_CHIP_LABEL_CHARS: usize = 20;
pub const MAX_STAT_VALUE_CHARS: usize = 16;
pub const MAX_STAT_LABEL_CHARS: usize = 24;
pub const MAX_TIMELINE_NOTE_CHARS: usize = 60;
pub const MAX_QUOTE_SOURCE_CHARS: usize = 30;
pub const MIN_HEIGHT_DP: u32 = 96;
pub const MAX_HEIGHT_DP: u32 = 420;

/// Accent tokens the client maps to theme colors; unknown values are dropped.
pub const ALLOWED_ACCENTS: &[&str] = &["accent", "accent2", "neutral"];
/// Card canvas layouts.
pub const ALLOWED_LAYOUTS: &[&str] = &["stack", "row", "grid", "hero"];
/// Block alignment hints.
pub const ALLOWED_ALIGNS: &[&str] = &["start", "center", "end"];
/// Block size hints (icon/text/stat).
pub const ALLOWED_SIZES: &[&str] = &["sm", "md", "lg"];
/// Icon tone hints.
pub const ALLOWED_ICON_TONES: &[&str] = &["accent", "muted"];
/// Chip tone hints.
pub const ALLOWED_CHIP_TONES: &[&str] = &["accent", "accent2", "neutral", "muted"];
/// Text block roles.
pub const ALLOWED_TEXT_ROLES: &[&str] = &["title", "subtitle", "body", "caption"];

/// SF Symbols allow-list for card icons (owner 2026-12-29: iOS app uses native
/// SF Symbols; no emoji, no Lucide names, no HTML). The client maps these names
/// to SF Symbols; unknown/empty icons are omitted (or the block is dropped when
/// the icon is its only content).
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

/// Stable short name of a block type (used in prompts/tests).
pub fn block_kind(block: &SuggestionBlock) -> &'static str {
    match block {
        SuggestionBlock::Text { .. } => "text",
        SuggestionBlock::Icon { .. } => "icon",
        SuggestionBlock::Timeline { .. } => "timeline",
        SuggestionBlock::Chips { .. } => "chips",
        SuggestionBlock::Stat { .. } => "stat",
        SuggestionBlock::Progress { .. } => "progress",
        SuggestionBlock::Button { .. } => "button",
        SuggestionBlock::Quote { .. } => "quote",
        SuggestionBlock::Divider { .. } => "divider",
        SuggestionBlock::Sparkline { .. } => "sparkline",
        SuggestionBlock::Bars { .. } => "bars",
    }
}

fn is_emoji_char(ch: char) -> bool {
    let c = ch as u32;
    c == 0x200D
        || (0xFE00..=0xFE0F).contains(&c)
        || (0x1F000..=0x1FAFF).contains(&c)
        || (0x2600..=0x26FF).contains(&c)
        || (0x2700..=0x27BF).contains(&c)
        || (0x2B00..=0x2BFF).contains(&c)
}

/// Removes HTML-like tags (`<...>`) so literal markup never reaches clients
/// even when the model disobeys the "no HTML" instruction.
fn strip_html_like(input: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

/// Normalizes a text field: strips HTML-like tags + emoji, replaces control
/// chars with spaces, collapses whitespace and truncates to `max_chars`.
fn clean_text(raw: &str, max_chars: usize) -> Option<String> {
    let cleaned = strip_html_like(raw);
    let mut out = String::new();
    let mut last_space = false;
    let mut count = 0usize;
    for ch in cleaned.trim().chars() {
        if is_emoji_char(ch) {
            continue;
        }
        let c = if ch == '\u{0}' || ch.is_control() {
            ' '
        } else {
            ch
        };
        if c.is_whitespace() {
            if !last_space && !out.is_empty() {
                if count >= max_chars {
                    break;
                }
                out.push(' ');
                count += 1;
            }
            last_space = true;
        } else {
            if count >= max_chars {
                break;
            }
            out.push(c);
            count += 1;
            last_space = false;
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

pub fn sanitize_layout(raw: &str) -> Option<String> {
    let v = raw.trim().to_ascii_lowercase();
    ALLOWED_LAYOUTS.contains(&v.as_str()).then(|| v.to_string())
}

pub fn sanitize_align(raw: &str) -> Option<String> {
    let v = raw.trim().to_ascii_lowercase();
    ALLOWED_ALIGNS.contains(&v.as_str()).then(|| v.to_string())
}

pub fn sanitize_size(raw: &str) -> Option<String> {
    let v = raw.trim().to_ascii_lowercase();
    ALLOWED_SIZES.contains(&v.as_str()).then(|| v.to_string())
}

fn sanitize_text_role(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "title" | "heading" => "title".to_string(),
        "subtitle" | "subhead" => "subtitle".to_string(),
        "caption" | "footnote" | "small" => "caption".to_string(),
        _ => "body".to_string(),
    }
}

fn text_max_chars(role: &str) -> usize {
    match role {
        "title" => MAX_TITLE_CHARS,
        "subtitle" => MAX_SUBTITLE_CHARS,
        "caption" => MAX_CAPTION_CHARS,
        _ => MAX_BODY_CHARS,
    }
}

fn sanitize_icon_tone(raw: &str) -> Option<String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "accent" | "primary" | "accent2" | "secondary" => Some("accent".to_string()),
        "muted" | "neutral" | "subtle" => Some("muted".to_string()),
        _ => None,
    }
}

fn sanitize_chip_tone(raw: &str) -> Option<String> {
    let v = raw.trim().to_ascii_lowercase();
    let mapped = match v.as_str() {
        "accent" | "primary" | "default" => "accent",
        "accent2" | "accent-2" | "secondary" => "accent2",
        "neutral" | "gray" | "grey" | "surface" => "neutral",
        "muted" | "subtle" => "muted",
        _ => return None,
    };
    ALLOWED_CHIP_TONES
        .contains(&mapped)
        .then(|| mapped.to_string())
}

fn as_f64_value(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

fn parse_span(value: Option<&Value>) -> Option<u8> {
    let n = as_f64_value(value?)?;
    if !n.is_finite() {
        return None;
    }
    Some(n.round().clamp(1.0, 3.0) as u8)
}

fn parse_height(value: Option<&Value>) -> Option<u32> {
    let n = as_f64_value(value?)?;
    if !n.is_finite() {
        return None;
    }
    Some(n.round().clamp(MIN_HEIGHT_DP as f64, MAX_HEIGHT_DP as f64) as u32)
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

fn block_align_span(obj: &serde_json::Map<String, Value>) -> (Option<String>, Option<u8>) {
    let align = obj
        .get("align")
        .and_then(Value::as_str)
        .and_then(sanitize_align);
    let span = parse_span(obj.get("span"));
    (align, span)
}

/// Parses + validates one block object. Unknown types and blocks that lose all
/// their meaningful fields (e.g. an invalid icon, an empty timeline, a button
/// with a non-allow-listed route) return `None` and are omitted.
fn parse_block(value: &Value) -> Option<SuggestionBlock> {
    let obj = value.as_object()?;
    let kind = obj
        .get("type")
        .and_then(Value::as_str)?
        .trim()
        .to_ascii_lowercase();
    let (align, span) = block_align_span(obj);
    let size = obj
        .get("size")
        .and_then(Value::as_str)
        .and_then(sanitize_size);
    match kind.as_str() {
        "text" => {
            let role =
                sanitize_text_role(obj.get("role").and_then(Value::as_str).unwrap_or("body"));
            let raw_text = obj
                .get("text")
                .or_else(|| obj.get("content"))
                .or_else(|| obj.get("value"))
                .and_then(Value::as_str)?;
            let text = clean_text(raw_text, text_max_chars(&role))?;
            Some(SuggestionBlock::Text {
                role,
                text,
                align,
                span,
                size,
            })
        }
        "icon" => {
            let sf = obj
                .get("sf")
                .or_else(|| obj.get("icon"))
                .or_else(|| obj.get("name"))
                .and_then(Value::as_str)
                .and_then(sanitize_icon)?;
            let tone = obj
                .get("tone")
                .and_then(Value::as_str)
                .and_then(sanitize_icon_tone);
            Some(SuggestionBlock::Icon {
                sf,
                size,
                tone,
                align,
                span,
            })
        }
        "timeline" => {
            let raw_items = obj.get("items")?.as_array()?;
            let mut items: Vec<SuggestionTimelineItem> = Vec::new();
            for item in raw_items {
                if items.len() >= MAX_TIMELINE_ITEMS {
                    break;
                }
                let Some(io) = item.as_object() else {
                    continue;
                };
                let Some(time) = io
                    .get("time")
                    .or_else(|| io.get("at"))
                    .and_then(Value::as_str)
                    .and_then(|s| clean_text(s, 16))
                else {
                    continue;
                };
                let Some(label) = io
                    .get("label")
                    .or_else(|| io.get("title"))
                    .and_then(Value::as_str)
                    .and_then(|s| clean_text(s, 30))
                else {
                    continue;
                };
                let note = io
                    .get("note")
                    .or_else(|| io.get("detail"))
                    .and_then(Value::as_str)
                    .and_then(|s| clean_text(s, MAX_TIMELINE_NOTE_CHARS));
                let icon = io
                    .get("icon")
                    .and_then(Value::as_str)
                    .and_then(sanitize_icon);
                items.push(SuggestionTimelineItem {
                    time,
                    label,
                    note,
                    icon,
                });
            }
            if items.is_empty() {
                None
            } else {
                Some(SuggestionBlock::Timeline { items, align, span })
            }
        }
        "chips" => {
            let raw_items = obj.get("items")?.as_array()?;
            let mut items: Vec<SuggestionChip> = Vec::new();
            for item in raw_items {
                if items.len() >= MAX_CHIPS {
                    break;
                }
                let (raw_label, raw_tone): (&str, Option<&str>) = match item {
                    Value::String(s) => (s.as_str(), None),
                    Value::Object(io) => (
                        io.get("label")
                            .or_else(|| io.get("text"))
                            .and_then(Value::as_str)
                            .unwrap_or(""),
                        io.get("tone").and_then(Value::as_str),
                    ),
                    _ => continue,
                };
                let Some(label) = clean_text(raw_label, MAX_CHIP_LABEL_CHARS) else {
                    continue;
                };
                let tone = raw_tone.and_then(sanitize_chip_tone);
                items.push(SuggestionChip { label, tone });
            }
            if items.is_empty() {
                None
            } else {
                Some(SuggestionBlock::Chips { items, align, span })
            }
        }
        "stat" => {
            let raw_value = match obj.get("value")? {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                _ => return None,
            };
            let value = clean_text(&raw_value, MAX_STAT_VALUE_CHARS)?;
            let label = obj
                .get("label")
                .or_else(|| obj.get("title"))
                .and_then(Value::as_str)
                .and_then(|s| clean_text(s, MAX_STAT_LABEL_CHARS))?;
            let icon = obj
                .get("icon")
                .or_else(|| obj.get("sf"))
                .and_then(Value::as_str)
                .and_then(sanitize_icon);
            Some(SuggestionBlock::Stat {
                value,
                label,
                icon,
                align,
                span,
                size,
            })
        }
        "progress" => {
            let value = as_f64_value(obj.get("value")?)?;
            if !value.is_finite() {
                return None;
            }
            let label = obj
                .get("label")
                .and_then(Value::as_str)
                .and_then(|s| clean_text(s, 30));
            Some(SuggestionBlock::Progress {
                value: value.round().clamp(0.0, 100.0) as u8,
                label,
                align,
                span,
            })
        }
        "button" => {
            let label = obj
                .get("label")
                .or_else(|| obj.get("title"))
                .and_then(Value::as_str)
                .and_then(|s| clean_text(s, MAX_ACTION_LABEL_CHARS))?;
            let route = obj
                .get("route")
                .or_else(|| obj.get("action"))
                .and_then(Value::as_str)
                .and_then(sanitize_route)?;
            Some(SuggestionBlock::Button {
                label,
                route: route.to_string(),
                align,
                span,
            })
        }
        "quote" => {
            let text = obj
                .get("text")
                .or_else(|| obj.get("quote"))
                .and_then(Value::as_str)
                .and_then(|s| clean_text(s, MAX_BODY_CHARS))?;
            let source = obj
                .get("source")
                .and_then(Value::as_str)
                .and_then(|s| clean_text(s, MAX_QUOTE_SOURCE_CHARS));
            Some(SuggestionBlock::Quote {
                text,
                source,
                align,
                span,
            })
        }
        "divider" => Some(SuggestionBlock::Divider { span }),
        "sparkline" | "bars" => {
            let raw_values = obj.get("values")?.as_array()?;
            let mut values: Vec<u8> = Vec::new();
            for v in raw_values {
                if values.len() >= MAX_CHART_VALUES {
                    break;
                }
                let Some(n) = as_f64_value(v) else {
                    continue;
                };
                if !n.is_finite() {
                    continue;
                }
                values.push(n.round().clamp(0.0, 100.0) as u8);
            }
            if values.is_empty() {
                return None;
            }
            let label = obj
                .get("label")
                .and_then(Value::as_str)
                .and_then(|s| clean_text(s, 24));
            if kind == "sparkline" {
                Some(SuggestionBlock::Sparkline {
                    values,
                    label,
                    align,
                    span,
                })
            } else {
                Some(SuggestionBlock::Bars {
                    values,
                    label,
                    align,
                    span,
                })
            }
        }
        _ => None,
    }
}

fn parse_blocks(obj: &serde_json::Map<String, Value>) -> Vec<SuggestionBlock> {
    let Some(raw_blocks) = obj.get("blocks").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut blocks: Vec<SuggestionBlock> = Vec::new();
    for raw in raw_blocks {
        if blocks.len() >= MAX_BLOCKS {
            break;
        }
        if let Some(block) = parse_block(raw) {
            blocks.push(block);
        }
    }
    blocks
}

/// Converts a legacy `{title, body, icon, action}` card into blocks. Legacy
/// cards must still provide a non-empty title (same contract as before).
fn legacy_blocks_from_card(
    obj: &serde_json::Map<String, Value>,
) -> Option<(Vec<SuggestionBlock>, Option<SuggestionAction>)> {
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
        .and_then(|s| clean_text(s, MAX_BODY_CHARS));
    let icon = obj
        .get("icon")
        .and_then(Value::as_str)
        .and_then(sanitize_icon);
    let action = obj.get("action").and_then(parse_action);
    let mut blocks: Vec<SuggestionBlock> = Vec::new();
    if let Some(sf) = &icon {
        blocks.push(SuggestionBlock::Icon {
            sf: sf.clone(),
            size: Some("lg".to_string()),
            tone: Some("accent".to_string()),
            align: None,
            span: None,
        });
    }
    blocks.push(SuggestionBlock::Text {
        role: "title".to_string(),
        text: title,
        align: None,
        span: None,
        size: None,
    });
    if let Some(text) = body {
        blocks.push(SuggestionBlock::Text {
            role: "body".to_string(),
            text,
            align: None,
            span: None,
            size: None,
        });
    }
    if let Some(action) = &action {
        if let Some(route) = &action.route {
            blocks.push(SuggestionBlock::Button {
                label: action.label.clone(),
                route: route.clone(),
                align: None,
                span: None,
            });
        }
    }
    Some((blocks, action))
}

/// Derives the legacy flattened summary (`title` / `body` / `icon` / `action`)
/// from the canvas blocks so older clients keep working.
fn derive_summary(
    blocks: &[SuggestionBlock],
    legacy_action: Option<SuggestionAction>,
) -> (String, String, Option<String>, Option<SuggestionAction>) {
    let mut title: Option<String> = None;
    let mut body: Option<String> = None;
    let mut icon: Option<String> = None;
    let mut action: Option<SuggestionAction> = None;

    for block in blocks {
        match block {
            SuggestionBlock::Text { role, text, .. } => {
                if role == "title" && title.is_none() {
                    title = Some(text.clone());
                }
            }
            SuggestionBlock::Icon { sf, .. } => {
                if icon.is_none() {
                    icon = Some(sf.clone());
                }
            }
            SuggestionBlock::Stat {
                icon: stat_icon, ..
            } => {
                if icon.is_none() {
                    if let Some(sf) = stat_icon {
                        icon = Some(sf.clone());
                    }
                }
            }
            SuggestionBlock::Button { label, route, .. } => {
                if action.is_none() {
                    action = Some(SuggestionAction {
                        label: label.clone(),
                        route: Some(route.clone()),
                    });
                }
            }
            _ => {}
        }
    }
    if icon.is_none() {
        if let Some(SuggestionBlock::Timeline { items, .. }) = blocks
            .iter()
            .find(|block| matches!(block, SuggestionBlock::Timeline { .. }))
        {
            icon = items.iter().find_map(|item| item.icon.clone());
        }
    }
    if title.is_none() {
        title = blocks.iter().find_map(|block| match block {
            SuggestionBlock::Text { text, .. } => Some(text.clone()),
            _ => None,
        });
    }
    for block in blocks {
        if let SuggestionBlock::Text { role, text, .. } = block {
            if title.as_deref() != Some(text.as_str())
                && matches!(role.as_str(), "body" | "subtitle")
            {
                body = Some(text.clone());
                break;
            }
        }
    }
    if body.is_none() {
        for block in blocks {
            if let SuggestionBlock::Text { text, .. } = block {
                if title.as_deref() != Some(text.as_str()) {
                    body = Some(text.clone());
                    break;
                }
            }
        }
    }
    if body.is_none() {
        for block in blocks {
            match block {
                SuggestionBlock::Quote { text, .. } => {
                    body = Some(text.clone());
                    break;
                }
                SuggestionBlock::Stat { value, label, .. } => {
                    body = Some(format!("{label}：{value}"));
                    break;
                }
                SuggestionBlock::Timeline { items, .. } => {
                    if !items.is_empty() {
                        body = Some(
                            items
                                .iter()
                                .map(|item| format!("{} {}", item.time, item.label))
                                .collect::<Vec<_>>()
                                .join(" · "),
                        );
                        break;
                    }
                }
                SuggestionBlock::Chips { items, .. } => {
                    if !items.is_empty() {
                        body = Some(
                            items
                                .iter()
                                .map(|chip| chip.label.as_str())
                                .collect::<Vec<_>>()
                                .join(" · "),
                        );
                        break;
                    }
                }
                _ => {}
            }
        }
    }
    if title.is_none() {
        for block in blocks {
            match block {
                SuggestionBlock::Stat { label, .. } => {
                    title = Some(label.clone());
                    break;
                }
                SuggestionBlock::Quote { text, .. } => {
                    title = Some(text.chars().take(MAX_TITLE_CHARS).collect());
                    break;
                }
                SuggestionBlock::Chips { items, .. } => {
                    if let Some(first) = items.first() {
                        title = Some(first.label.clone());
                        break;
                    }
                }
                SuggestionBlock::Timeline { items, .. } => {
                    if let Some(first) = items.first() {
                        title = Some(first.label.clone());
                        break;
                    }
                }
                SuggestionBlock::Button { label, .. } => {
                    title = Some(label.clone());
                    break;
                }
                _ => {}
            }
        }
    }
    (
        title.unwrap_or_default(),
        body.unwrap_or_default(),
        icon,
        action.or(legacy_action),
    )
}

fn sanitize_card_value(
    value: &Value,
    used_ids: &mut Vec<String>,
    now: DateTime<Utc>,
) -> Option<SuggestionCard> {
    let obj = value.as_object()?;
    let mut legacy_action = obj.get("action").and_then(parse_action);
    let mut blocks = parse_blocks(obj);
    if blocks.is_empty() {
        let (legacy_blocks, action) = legacy_blocks_from_card(obj)?;
        blocks = legacy_blocks;
        if legacy_action.is_none() {
            legacy_action = action;
        }
    }
    if blocks.len() > MAX_BLOCKS {
        blocks.truncate(MAX_BLOCKS);
    }
    // A card needs at least one meaningful (non-divider) block.
    if !blocks
        .iter()
        .any(|block| !matches!(block, SuggestionBlock::Divider { .. }))
    {
        return None;
    }
    let (title, body, icon, action) = derive_summary(&blocks, legacy_action);
    if title.trim().is_empty() {
        return None;
    }
    let raw_id = obj.get("id").and_then(Value::as_str).unwrap_or("");
    let id = normalize_id(raw_id, used_ids);
    let layout = obj
        .get("layout")
        .and_then(Value::as_str)
        .and_then(sanitize_layout)
        .unwrap_or_else(|| "stack".to_string());
    let accent = obj
        .get("accent")
        .and_then(Value::as_str)
        .and_then(sanitize_accent);
    let height = parse_height(obj.get("height"));
    Some(SuggestionCard {
        id,
        layout,
        blocks,
        accent,
        height,
        title,
        body,
        icon,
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

/// Parses + validates canvas-style model output. Returns `None` when neither a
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

    fn block_types(card: &SuggestionCard) -> Vec<&'static str> {
        card.blocks
            .iter()
            .map(|block| match block {
                SuggestionBlock::Text { .. } => "text",
                SuggestionBlock::Icon { .. } => "icon",
                SuggestionBlock::Timeline { .. } => "timeline",
                SuggestionBlock::Chips { .. } => "chips",
                SuggestionBlock::Stat { .. } => "stat",
                SuggestionBlock::Progress { .. } => "progress",
                SuggestionBlock::Button { .. } => "button",
                SuggestionBlock::Quote { .. } => "quote",
                SuggestionBlock::Divider { .. } => "divider",
                SuggestionBlock::Sparkline { .. } => "sparkline",
                SuggestionBlock::Bars { .. } => "bars",
            })
            .collect()
    }

    #[test]
    fn parses_canvas_blocks_and_derives_legacy_summary() {
        let out = json!({
            "cards": [{
                "id": "Canvas Hero!",
                "layout": "hero",
                "accent": "accent",
                "height": 240,
                "blocks": [
                    {"type": "icon", "sf": "sparkles", "size": "lg", "tone": "accent", "align": "center"},
                    {"type": "text", "role": "title", "text": "今晚安排", "align": "center", "span": 2},
                    {"type": "text", "role": "subtitle", "text": "给朋友回个消息"},
                    {"type": "timeline", "items": [
                        {"time": "19:00", "label": "喝茶", "note": "乌龙", "icon": "clock"},
                        {"time": "20:00", "label": "看书", "icon": "not-an-icon"}
                    ]},
                    {"type": "stat", "value": "2", "label": "未读", "icon": "message.fill"},
                    {"type": "progress", "value": 140, "label": "进度"},
                    {"type": "chips", "items": [{"label": "轻松", "tone": "accent"}, "晚间"]},
                    {"type": "quote", "text": "慢慢来", "source": "今日"},
                    {"type": "divider", "span": 9},
                    {"type": "sparkline", "values": [-5, 50, 120, "70", 30], "label": "趋势"},
                    {"type": "bars", "values": [10, 20, 30]},
                    {"type": "button", "label": "查看会话", "route": "open_chats"}
                ]
            }]
        });
        let parsed = parse_ai_output(&out.to_string(), now()).unwrap();
        assert_eq!(parsed.cards.len(), 1);
        let card = &parsed.cards[0];
        assert_eq!(card.id, "canvas-hero");
        assert_eq!(card.layout, "hero");
        assert_eq!(card.accent.as_deref(), Some("accent"));
        assert_eq!(card.height, Some(240));
        assert_eq!(card.blocks.len(), 12);
        assert_eq!(
            block_types(card),
            vec![
                "icon",
                "text",
                "text",
                "timeline",
                "stat",
                "progress",
                "chips",
                "quote",
                "divider",
                "sparkline",
                "bars",
                "button"
            ]
        );
        match &card.blocks[0] {
            SuggestionBlock::Icon {
                sf,
                size,
                tone,
                align,
                ..
            } => {
                assert_eq!(sf, "sparkles");
                assert_eq!(size.as_deref(), Some("lg"));
                assert_eq!(tone.as_deref(), Some("accent"));
                assert_eq!(align.as_deref(), Some("center"));
            }
            other => panic!("expected icon block, got {other:?}"),
        }
        match &card.blocks[1] {
            SuggestionBlock::Text {
                role,
                text,
                align,
                span,
                ..
            } => {
                assert_eq!(role, "title");
                assert_eq!(text, "今晚安排");
                assert_eq!(align.as_deref(), Some("center"));
                assert_eq!(*span, Some(2));
            }
            other => panic!("expected text block, got {other:?}"),
        }
        match &card.blocks[3] {
            SuggestionBlock::Timeline { items, .. } => {
                assert_eq!(items.len(), 2);
                assert_eq!(items[0].time, "19:00");
                assert_eq!(items[0].note.as_deref(), Some("乌龙"));
                assert_eq!(items[0].icon.as_deref(), Some("clock"));
                assert!(items[1].icon.is_none(), "invalid timeline icon dropped");
            }
            other => panic!("expected timeline block, got {other:?}"),
        }
        match &card.blocks[4] {
            SuggestionBlock::Stat {
                value, label, icon, ..
            } => {
                assert_eq!(value, "2");
                assert_eq!(label, "未读");
                assert_eq!(icon.as_deref(), Some("message.fill"));
            }
            other => panic!("expected stat block, got {other:?}"),
        }
        match &card.blocks[5] {
            SuggestionBlock::Progress { value, label, .. } => {
                assert_eq!(*value, 100, "progress clamped to 0..=100");
                assert_eq!(label.as_deref(), Some("进度"));
            }
            other => panic!("expected progress block, got {other:?}"),
        }
        match &card.blocks[6] {
            SuggestionBlock::Chips { items, .. } => {
                assert_eq!(items.len(), 2);
                assert_eq!(items[0].label, "轻松");
                assert_eq!(items[0].tone.as_deref(), Some("accent"));
                assert_eq!(items[1].label, "晚间");
                assert!(items[1].tone.is_none());
            }
            other => panic!("expected chips block, got {other:?}"),
        }
        match &card.blocks[8] {
            SuggestionBlock::Divider { span } => assert_eq!(*span, Some(3), "span clamped 1..=3"),
            other => panic!("expected divider block, got {other:?}"),
        }
        match &card.blocks[9] {
            SuggestionBlock::Sparkline { values, label, .. } => {
                assert_eq!(values, &vec![0u8, 50, 100, 70, 30]);
                assert_eq!(label.as_deref(), Some("趋势"));
            }
            other => panic!("expected sparkline block, got {other:?}"),
        }
        match &card.blocks[10] {
            SuggestionBlock::Bars { values, .. } => assert_eq!(values, &vec![10u8, 20, 30]),
            other => panic!("expected bars block, got {other:?}"),
        }
        match &card.blocks[11] {
            SuggestionBlock::Button { label, route, .. } => {
                assert_eq!(label, "查看会话");
                assert_eq!(route, "open_chats");
            }
            other => panic!("expected button block, got {other:?}"),
        }
        // Legacy flattened summary derived from blocks.
        assert_eq!(card.title, "今晚安排");
        assert_eq!(card.body, "给朋友回个消息");
        assert_eq!(card.icon.as_deref(), Some("sparkles"));
        assert_eq!(
            card.action,
            Some(SuggestionAction {
                label: "查看会话".into(),
                route: Some("open_chats".into())
            })
        );
        // No HTML field exists on structured cards (owner pivot).
        let serialized = serde_json::to_value(card).unwrap();
        assert!(serialized.get("html").is_none());
        assert_eq!(serialized["blocks"][1]["type"], "text");
        assert_eq!(serialized["blocks"][3]["type"], "timeline");
        assert_eq!(parsed.items.len(), 1);
        assert_eq!(parsed.items[0].title, "今晚安排");
        assert_eq!(parsed.items[0].detail, "给朋友回个消息");
        assert_eq!(parsed.items[0].action.as_deref(), Some("查看会话"));
    }

    #[test]
    fn invalid_blocks_routes_icons_and_emoji_are_ignored() {
        let out = json!({
            "cards": [
                {
                    "id": "filter",
                    "layout": "bogus",
                    "height": 9999,
                    "blocks": [
                        {"type": "icon", "sf": "✨"},
                        {"type": "text", "role": "title", "text": "问候 👋 朋友"},
                        {"type": "text", "role": "body", "text": "👋🔥 发条消息 ✨"},
                        {"type": "button", "label": "坏", "route": "javascript:alert(1)"},
                        {"type": "button", "label": "好", "route": "open_chats"},
                        {"type": "progress", "value": "not-a-number"},
                        {"type": "chips", "items": []},
                        {"type": "timeline", "items": [{"time": "x"}]},
                        {"type": "text", "role": "title", "text": "   "},
                        {"type": "unknown", "text": "ignored"},
                        {"type": "text", "role": "body", "text": "<b>bold</b> <script>alert(1)</script>", "css": "color:red", "script": "x"}
                    ]
                },
                {"id": "only-divider", "blocks": [{"type": "divider"}]},
                {
                    "id": "all-bad",
                    "blocks": [
                        {"type": "icon", "sf": "message-circle"},
                        {"type": "button", "label": "x", "route": "open_nuke"}
                    ]
                }
            ]
        });
        let parsed = parse_ai_output(&out.to_string(), now()).unwrap();
        assert_eq!(parsed.cards.len(), 1);
        let card = &parsed.cards[0];
        assert_eq!(card.layout, "stack", "invalid layout falls back to stack");
        assert_eq!(card.height, Some(MAX_HEIGHT_DP), "height clamped to max");
        assert_eq!(
            block_types(card),
            vec!["text", "text", "button", "text"],
            "invalid icon/progress/chips/timeline/empty title/unknown/bad button dropped"
        );
        assert_eq!(card.title, "问候 朋友");
        assert_eq!(card.body, "发条消息");
        assert_eq!(card.icon, None);
        assert_eq!(
            card.action,
            Some(SuggestionAction {
                label: "好".into(),
                route: Some("open_chats".into())
            })
        );
        match &card.blocks[2] {
            SuggestionBlock::Button { label, route, .. } => {
                assert_eq!(label, "好");
                assert_eq!(route, "open_chats");
            }
            other => panic!("expected button, got {other:?}"),
        }
        match &card.blocks[3] {
            SuggestionBlock::Text { text, .. } => assert_eq!(text, "bold alert(1)"),
            other => panic!("expected text, got {other:?}"),
        }
        let serialized = serde_json::to_value(card).unwrap().to_string();
        assert!(!serialized.contains("👋"), "no emoji leaks");
        assert!(!serialized.contains("javascript:"));
        assert!(!serialized.contains("message-circle"));
        assert!(!serialized.contains("<script"));
        assert!(!serialized.contains("\"html\""));
        assert!(!serialized.contains("\"css\""));
        assert!(!serialized.contains("\"script\""));
    }

    #[test]
    fn limits_truncate_blocks_arrays_and_text() {
        let mut blocks: Vec<Value> = Vec::new();
        for i in 0..20 {
            blocks.push(json!({"type": "text", "role": "title", "text": format!("建议{i}")}));
        }
        let card = parse_ai_output(
            &json!({"cards": [{"id": "cap", "blocks": blocks}]}).to_string(),
            now(),
        )
        .unwrap()
        .cards
        .remove(0);
        assert_eq!(card.blocks.len(), MAX_BLOCKS, "blocks capped at 12");

        let timeline_items: Vec<Value> = (0..10)
            .map(
                |i| json!({"time": format!("{i}:00"), "label": format!("事项{i}"), "note": "说明"}),
            )
            .collect();
        let chips: Vec<Value> = (0..10)
            .map(|i| json!({"label": format!("标签{i}"), "tone": "secondary"}))
            .collect();
        let values: Vec<Value> = (0..30).map(|i| json!(i * 4)).collect();
        let big = "标".repeat(80);
        let out = json!({"cards": [{
            "id": "limits",
            "blocks": [
                {"type": "text", "role": "title", "text": "标".repeat(50)},
                {"type": "text", "role": "subtitle", "text": "副".repeat(100)},
                {"type": "text", "role": "body", "text": "文".repeat(300)},
                {"type": "text", "role": "caption", "text": "注".repeat(200)},
                {"type": "text", "role": "weird", "text": big, "span": 99, "align": "justify", "size": "xl"},
                {"type": "timeline", "items": timeline_items},
                {"type": "chips", "items": chips},
                {"type": "sparkline", "values": values},
                {"type": "bars", "values": values},
                {"type": "icon", "sf": "Bell", "tone": "rainbow", "size": "xl"}
            ]
        }]});
        let card = parse_ai_output(&out.to_string(), now())
            .unwrap()
            .cards
            .remove(0);
        let texts: Vec<&SuggestionBlock> = card
            .blocks
            .iter()
            .filter(|b| matches!(b, SuggestionBlock::Text { .. }))
            .collect();
        assert_eq!(texts.len(), 5);
        let chars = |block: &SuggestionBlock| match block {
            SuggestionBlock::Text { text, .. } => text.chars().count(),
            _ => 0,
        };
        assert_eq!(chars(texts[0]), MAX_TITLE_CHARS);
        assert_eq!(chars(texts[1]), MAX_SUBTITLE_CHARS);
        assert_eq!(chars(texts[2]), MAX_BODY_CHARS);
        assert_eq!(chars(texts[3]), MAX_CAPTION_CHARS);
        match texts[4] {
            SuggestionBlock::Text {
                role,
                span,
                align,
                size,
                ..
            } => {
                assert_eq!(role, "body", "unknown role defaults to body");
                assert_eq!(*span, Some(3), "span clamped to 3");
                assert!(align.is_none(), "invalid align dropped");
                assert!(size.is_none(), "invalid size dropped");
            }
            _ => unreachable!(),
        }
        match &card.blocks[5] {
            SuggestionBlock::Timeline { items, .. } => {
                assert_eq!(items.len(), MAX_TIMELINE_ITEMS)
            }
            other => panic!("expected timeline, got {other:?}"),
        }
        match &card.blocks[6] {
            SuggestionBlock::Chips { items, .. } => {
                assert_eq!(items.len(), MAX_CHIPS);
                assert_eq!(items[0].tone.as_deref(), Some("accent2"));
            }
            other => panic!("expected chips, got {other:?}"),
        }
        match &card.blocks[7] {
            SuggestionBlock::Sparkline { values, .. } => {
                assert_eq!(values.len(), MAX_CHART_VALUES);
                assert_eq!(values[0], 0);
                assert_eq!(values[15], 60);
            }
            other => panic!("expected sparkline, got {other:?}"),
        }
        match &card.blocks[8] {
            SuggestionBlock::Bars { values, .. } => {
                assert_eq!(values.len(), MAX_CHART_VALUES);
                assert_eq!(*values.last().unwrap(), 60, "first 16 values kept");
            }
            other => panic!("expected bars, got {other:?}"),
        }
        match &card.blocks[9] {
            SuggestionBlock::Icon { sf, tone, size, .. } => {
                assert_eq!(sf, "bell");
                assert!(tone.is_none(), "invalid tone dropped");
                assert!(size.is_none());
            }
            other => panic!("expected icon, got {other:?}"),
        }
    }

    #[test]
    fn legacy_title_body_card_is_converted_to_blocks() {
        let out = json!({
            "cards": [
                {
                    "id": "Unread Focus!",
                    "title": "回复未读消息",
                    "body": "有 2 条未读消息，回一句就好",
                    "icon": "message.fill",
                    "accent": "secondary",
                    "action": {"label": "查看会话", "route": "open_chats"},
                    "html": "<script>alert(1)</script>",
                    "height": 999
                },
                {
                    "id": "plain-action",
                    "title": "处理好友申请",
                    "body": "有 1 个好友申请等待处理",
                    "icon": "flag",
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
        let card = &parsed.cards[0];
        assert_eq!(card.id, "unread-focus");
        assert_eq!(card.layout, "stack");
        assert_eq!(card.height, Some(MAX_HEIGHT_DP));
        assert_eq!(card.title, "回复未读消息");
        assert_eq!(card.body, "有 2 条未读消息，回一句就好");
        assert_eq!(card.icon.as_deref(), Some("message.fill"));
        assert_eq!(card.accent.as_deref(), Some("accent2"));
        assert_eq!(
            card.action,
            Some(SuggestionAction {
                label: "查看会话".into(),
                route: Some("open_chats".into())
            })
        );
        assert_eq!(block_types(card), vec!["icon", "text", "text", "button"]);
        let serialized = serde_json::to_value(card).unwrap();
        assert!(serialized.get("html").is_none());
        let second = &parsed.cards[1];
        assert_eq!(second.id, "plain-action");
        assert_eq!(block_types(second), vec!["icon", "text", "text"]);
        assert_eq!(
            second.action.as_ref().map(|a| a.label.as_str()),
            Some("打开")
        );
        assert!(second.action.as_ref().unwrap().route.is_none());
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
        assert_eq!(sanitize_layout(" Grid "), Some("grid".into()));
        assert!(sanitize_layout("masonry").is_none());
        assert_eq!(sanitize_align("CENTER"), Some("center".into()));
        assert!(sanitize_align("justify").is_none());
        assert_eq!(sanitize_size("Lg"), Some("lg".into()));
        assert!(sanitize_size("xl").is_none());
        assert_eq!(sanitize_icon_tone("secondary"), Some("accent".into()));
        assert_eq!(sanitize_icon_tone("muted"), Some("muted".into()));
        assert!(sanitize_icon_tone("rainbow").is_none());
        assert_eq!(sanitize_chip_tone("secondary"), Some("accent2".into()));
        assert!(sanitize_chip_tone("rainbow").is_none());
        // Duplicate ids are normalized with a numeric suffix.
        let dup = json!({"cards": [
            {"id": "Focus Card!", "title": "回复未读", "body": "x"},
            {"id": "focus-card", "title": "处理申请", "body": "y"}
        ]});
        let parsed = parse_ai_output(&dup.to_string(), now()).unwrap();
        assert_eq!(parsed.cards[0].id, "focus-card");
        assert_eq!(parsed.cards[1].id, "focus-card-2");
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
        assert!(parse_ai_output(
            r#"{"cards":[{"id":"x","blocks":[{"type":"icon","sf":"nope"}]}]}"#,
            now()
        )
        .is_none());
        assert!(parse_ai_output("{}", now()).is_none());
        // Invalid blocks but valid legacy items fallback -> items only.
        let fallback = json!({
            "cards": [{"id": "x", "blocks": [{"type": "divider"}]}],
            "items": [{"title": "先回消息", "detail": "有未读"}]
        });
        let parsed = parse_ai_output(&fallback.to_string(), now()).unwrap();
        assert!(parsed.cards.is_empty());
        assert_eq!(parsed.items[0].title, "先回消息");
    }

    #[test]
    fn single_card_replace_parses_canvas_and_legacy_card() {
        let out = json!({"cards": [{
            "id": "new",
            "layout": "row",
            "blocks": [
                {"type": "icon", "sf": "heart", "size": "md"},
                {"type": "text", "role": "title", "text": "换个建议"},
                {"type": "quote", "text": "试试给朋友点个赞"},
                {"type": "button", "label": "去朋友圈", "route": "open_moments"}
            ]
        }]});
        let card = parse_ai_single_card(&out.to_string(), now()).unwrap();
        assert_eq!(card.id, "new");
        assert_eq!(card.layout, "row");
        assert_eq!(card.title, "换个建议");
        assert_eq!(card.body, "试试给朋友点个赞");
        assert_eq!(card.icon.as_deref(), Some("heart"));
        assert_eq!(
            card.action.as_ref().unwrap().route.as_deref(),
            Some("open_moments")
        );
        assert_eq!(block_types(&card), vec!["icon", "text", "quote", "button"]);
        // Bare legacy card object is accepted too.
        let bare = json!({"title": "单卡", "body": "直接返回一个卡片对象"});
        assert!(parse_ai_single_card(&bare.to_string(), now()).is_some());
        assert!(parse_ai_single_card("nope", now()).is_none());
    }

    #[test]
    fn at_most_five_cards() {
        let cards: Vec<Value> = (0..8)
            .map(|i| {
                json!({
                    "id": format!("c{i}"),
                    "blocks": [{"type": "text", "role": "title", "text": format!("建议{i}")}]
                })
            })
            .collect();
        let parsed = parse_ai_output(&json!({"cards": cards}).to_string(), now()).unwrap();
        assert_eq!(parsed.cards.len(), MAX_CARDS);
    }
}
