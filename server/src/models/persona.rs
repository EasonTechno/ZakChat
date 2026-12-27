//! Seven-dimension persona model and distillation prompts.
//!
//! Ported from RainChat's `immortal-skill` persona contract (`persona.ts`):
//! dimension keys/order are fixed by the product contract —
//! `closeness / initiative / stability / expressiveness / humor / boundaries /
//! routine` — and every dimension is a `0..1` number. Distillation output is a
//! single JSON object `{name, tone, rhythm, catchphrases, summary, topics,
//! quirks, dims}`.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

pub const PERSONA_DIMENSION_KEYS: [&str; 7] = [
    "closeness",
    "initiative",
    "stability",
    "expressiveness",
    "humor",
    "boundaries",
    "routine",
];

/// Version tag stored with every structured persona payload.
pub const PERSONA_SOURCE_VERSION: &str = "immortal-skill-7d-v1";

pub const DIMENSION_LABELS: [(&str, &str); 7] = [
    ("closeness", "亲近度（对对方的熟络程度）"),
    ("initiative", "主动度（主动开启话题的程度）"),
    ("stability", "情绪稳定（情绪与态度的稳定程度）"),
    ("expressiveness", "表达能力（话多、使用表情与语气词的程度）"),
    ("humor", "幽默感（开玩笑、自嘲的频率）"),
    ("boundaries", "边界感（保持距离、拒绝越界的程度）"),
    ("routine", "生活规律（作息与回复节奏的固定程度）"),
];

pub fn dimension_label(key: &str) -> Option<&'static str> {
    DIMENSION_LABELS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, label)| *label)
}

pub fn dimension_labels() -> BTreeMap<String, String> {
    DIMENSION_LABELS
        .iter()
        .map(|(k, label)| ((*k).to_string(), (*label).to_string()))
        .collect()
}

/// The seven 0..1 dimensions. Missing/invalid values default to `0.5`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct PersonaDims {
    pub closeness: f64,
    pub initiative: f64,
    pub stability: f64,
    pub expressiveness: f64,
    pub humor: f64,
    pub boundaries: f64,
    pub routine: f64,
}

impl Default for PersonaDims {
    fn default() -> Self {
        Self::neutral()
    }
}

impl PersonaDims {
    pub const fn neutral() -> Self {
        Self {
            closeness: 0.5,
            initiative: 0.5,
            stability: 0.5,
            expressiveness: 0.5,
            humor: 0.5,
            boundaries: 0.5,
            routine: 0.5,
        }
    }

    pub fn get(&self, key: &str) -> f64 {
        match key {
            "closeness" => self.closeness,
            "initiative" => self.initiative,
            "stability" => self.stability,
            "expressiveness" => self.expressiveness,
            "humor" => self.humor,
            "boundaries" => self.boundaries,
            "routine" => self.routine,
            _ => 0.5,
        }
    }

    pub fn set(&mut self, key: &str, value: f64) {
        let value = clamp01(value);
        match key {
            "closeness" => self.closeness = value,
            "initiative" => self.initiative = value,
            "stability" => self.stability = value,
            "expressiveness" => self.expressiveness = value,
            "humor" => self.humor = value,
            "boundaries" => self.boundaries = value,
            "routine" => self.routine = value,
            _ => {}
        }
    }

    /// Ordered `(key, value)` pairs (product contract order).
    pub fn entries(&self) -> Vec<(&'static str, f64)> {
        PERSONA_DIMENSION_KEYS
            .iter()
            .map(|k| (*k, self.get(k)))
            .collect()
    }

    pub fn to_map(&self) -> BTreeMap<String, f64> {
        self.entries()
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect()
    }

    /// Tolerant parser: accepts numbers or numeric strings, clamps to 0..1,
    /// falls back to 0.5 for missing/non-finite values.
    pub fn from_value(raw: &Value) -> Self {
        let mut dims = Self::neutral();
        let Some(obj) = raw.as_object() else {
            return dims;
        };
        for key in PERSONA_DIMENSION_KEYS {
            let parsed = obj.get(key).and_then(|v| {
                let n = match v {
                    Value::Number(n) => n.as_f64(),
                    Value::String(s) => s.trim().parse::<f64>().ok(),
                    _ => None,
                }?;
                if n.is_finite() {
                    Some(n)
                } else {
                    None
                }
            });
            if let Some(n) = parsed {
                dims.set(key, n);
            }
        }
        dims
    }
}

impl<'de> Deserialize<'de> for PersonaDims {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = Value::deserialize(deserializer)?;
        Ok(Self::from_value(&value))
    }
}

fn clamp01(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.5;
    }
    let clamped = value.clamp(0.0, 1.0);
    (clamped * 1000.0).round() / 1000.0
}

/// Structured persona stored in `virtual_contacts.distilled_persona` /
/// `persona_distillations.result_persona` as JSON text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Persona {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub tone: String,
    #[serde(default)]
    pub rhythm: String,
    #[serde(default)]
    pub catchphrases: Vec<String>,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub topics: Vec<String>,
    #[serde(default)]
    pub quirks: Vec<String>,
    #[serde(default)]
    pub dims: PersonaDims,
}

impl Persona {
    pub fn empty(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            tone: String::new(),
            rhythm: String::new(),
            catchphrases: Vec::new(),
            summary: String::new(),
            topics: Vec::new(),
            quirks: Vec::new(),
            dims: PersonaDims::neutral(),
        }
    }
}

/// API view of a structured persona with explicit dimension labels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersonaView {
    pub name: String,
    pub tone: String,
    pub rhythm: String,
    pub catchphrases: Vec<String>,
    pub summary: String,
    pub topics: Vec<String>,
    pub quirks: Vec<String>,
    pub dims: PersonaDims,
    pub dim_labels: BTreeMap<String, String>,
    pub source_version: String,
}

impl From<&Persona> for PersonaView {
    fn from(p: &Persona) -> Self {
        Self {
            name: p.name.clone(),
            tone: p.tone.clone(),
            rhythm: p.rhythm.clone(),
            catchphrases: p.catchphrases.clone(),
            summary: p.summary.clone(),
            topics: p.topics.clone(),
            quirks: p.quirks.clone(),
            dims: p.dims,
            dim_labels: dimension_labels(),
            source_version: PERSONA_SOURCE_VERSION.to_string(),
        }
    }
}

impl PersonaView {
    pub fn to_persona(&self) -> Persona {
        Persona {
            name: self.name.clone(),
            tone: self.tone.clone(),
            rhythm: self.rhythm.clone(),
            catchphrases: self.catchphrases.clone(),
            summary: self.summary.clone(),
            topics: self.topics.clone(),
            quirks: self.quirks.clone(),
            dims: self.dims,
        }
    }
}

const PLACEHOLDER_NAMES: [&str; 9] = [
    "未具名",
    "未命名",
    "未知",
    "无名",
    "unknown",
    "unnamed",
    "n/a",
    "none",
    "null",
];

fn string_array(raw: Option<&Value>, max_items: usize, max_len: usize) -> Vec<String> {
    let Some(items) = raw.and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in items {
        let Some(text) = item.as_str() else {
            continue;
        };
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        let clipped: String = trimmed.chars().take(max_len).collect();
        if !out.contains(&clipped) {
            out.push(clipped);
        }
        if out.len() >= max_items {
            break;
        }
    }
    out
}

fn persona_name(raw: Option<&Value>, fallback_name: &str) -> String {
    let Some(name) = raw.and_then(|v| v.as_str()).map(str::trim) else {
        return fallback_name.to_string();
    };
    if name.is_empty() {
        return fallback_name.to_string();
    }
    if PLACEHOLDER_NAMES.contains(&name.to_ascii_lowercase().as_str()) {
        return if fallback_name.is_empty() {
            name.to_string()
        } else {
            fallback_name.to_string()
        };
    }
    name.to_string()
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        text.chars().take(max).collect()
    }
}

fn optional_text(raw: Option<&Value>) -> String {
    raw.and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("")
        .to_string()
}

/// Validate and normalize a persona payload (LLM output / stored JSON / API
/// input). Malformed fields fall back to safe defaults instead of failing, so
/// partial output still yields a usable persona — mirroring `persona.ts`.
pub fn normalize_persona(input: &Value, fallback_name: &str) -> Persona {
    let obj = input.as_object();
    let dims = obj
        .and_then(|o| o.get("dims"))
        .map(PersonaDims::from_value)
        .unwrap_or_default();
    Persona {
        name: truncate_chars(
            &persona_name(obj.and_then(|o| o.get("name")), fallback_name),
            80,
        ),
        tone: truncate_chars(&optional_text(obj.and_then(|o| o.get("tone"))), 100),
        rhythm: truncate_chars(&optional_text(obj.and_then(|o| o.get("rhythm"))), 100),
        catchphrases: string_array(obj.and_then(|o| o.get("catchphrases")), 5, 60),
        summary: truncate_chars(&optional_text(obj.and_then(|o| o.get("summary"))), 300),
        topics: string_array(obj.and_then(|o| o.get("topics")), 6, 40),
        quirks: string_array(obj.and_then(|o| o.get("quirks")), 5, 80),
        dims,
    }
}

/// Serializes a persona to JSON text bounded to 4000 characters (the DB
/// column limit), trimming verbose fields if needed.
pub fn to_stored_json(persona: &Persona) -> String {
    let mut candidate = persona.clone();
    loop {
        let text = serde_json::to_string(&candidate).unwrap_or_default();
        if text.chars().count() <= 4000 {
            return text;
        }
        if candidate.summary.chars().count() > 80 {
            candidate.summary = truncate_chars(&candidate.summary, 80);
        } else if !candidate.catchphrases.is_empty() {
            candidate.catchphrases.pop();
        } else if !candidate.quirks.is_empty() {
            candidate.quirks.pop();
        } else if !candidate.topics.is_empty() {
            candidate.topics.pop();
        } else if candidate.summary.chars().count() > 20 {
            candidate.summary = truncate_chars(&candidate.summary, 20);
        } else if !candidate.tone.is_empty() {
            candidate.tone.clear();
        } else if !candidate.rhythm.is_empty() {
            candidate.rhythm.clear();
        } else if candidate.name.chars().count() > 1 {
            let half = candidate.name.chars().count() / 2;
            candidate.name = truncate_chars(&candidate.name, half);
        } else {
            return truncate_chars(&text, 4000);
        }
    }
}

/// Parse a stored persona string (JSON text) into a structured `Persona`.
/// Legacy plain-text distilled personas return `None`.
pub fn parse_stored_persona(stored: &str, fallback_name: &str) -> Option<Persona> {
    let parsed = extract_json_object(stored)?;
    let obj = parsed.as_object()?;
    let looks_like_persona =
        obj.contains_key("dims") || obj.contains_key("summary") || obj.contains_key("catchphrases");
    if !looks_like_persona {
        return None;
    }
    Some(normalize_persona(&parsed, fallback_name))
}

/// Extract the first complete top-level JSON object from arbitrary model text.
/// Tolerates ```json fences, leading/trailing chatter and braces inside string
/// literals.
pub fn extract_json_object(text: &str) -> Option<Value> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut candidates: Vec<String> = Vec::new();
    if let Some(fenced) = extract_fence(trimmed) {
        candidates.push(fenced);
    }
    candidates.push(trimmed.to_string());
    for candidate in candidates {
        if let Ok(parsed) = serde_json::from_str::<Value>(&candidate) {
            if parsed.is_object() {
                return Some(parsed);
            }
        }
        let Some(start) = candidate.find('{') else {
            continue;
        };
        let chars: Vec<char> = candidate.chars().collect();
        let start_idx = candidate[..start].chars().count();
        let mut depth = 0i32;
        let mut in_string = false;
        let mut escaped = false;
        for (idx, ch) in chars.iter().enumerate().skip(start_idx) {
            if in_string {
                if escaped {
                    escaped = false;
                } else if *ch == '\\' {
                    escaped = true;
                } else if *ch == '"' {
                    in_string = false;
                }
                continue;
            }
            match ch {
                '"' => in_string = true,
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        let slice: String = chars[start_idx..=idx].iter().collect();
                        if let Ok(parsed) = serde_json::from_str::<Value>(&slice) {
                            if parsed.is_object() {
                                return Some(parsed);
                            }
                        }
                        break;
                    }
                }
                _ => {}
            }
        }
    }
    None
}

fn extract_fence(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let start = lower.find("```")?;
    let after = &text[start + 3..];
    let after_lower = after.to_ascii_lowercase();
    let body_start = if after_lower.starts_with("json") {
        4
    } else {
        0
    };
    let body = &after[body_start..];
    let end = body.find("```")?;
    let inner = body[..end].trim();
    if inner.is_empty() {
        None
    } else {
        Some(inner.to_string())
    }
}

/// System prompt for LLM distillation (mirrors `DISTILL_SYSTEM_PROMPT` in
/// RainChat `persona.ts`, with Chinese dimension labels).
pub fn distill_system_prompt() -> String {
    let dims = PERSONA_DIMENSION_KEYS
        .iter()
        .map(|k| format!("{k}={}", dimension_label(k).unwrap_or(k)))
        .collect::<Vec<_>>()
        .join("；");
    [
        "你是一个人格蒸馏器。你会收到某个真实用户以自己身份发出的一系列消息（impersonation 记忆）。",
        "你的任务：仅根据这些消息，推断这个人说话的方式，输出一个 JSON 对象。",
        "",
        "输出必须且只能是一个 JSON 对象，不要解释、不要 markdown 代码块、不要任何多余文字。",
        "字段如下：",
        r#"{ "name": string, "tone": string, "rhythm": string, "catchphrases": string[], "summary": string, "topics": string[], "quirks": string[], "dims": { "closeness": number, "initiative": number, "stability": number, "expressiveness": number, "humor": number, "boundaries": number, "routine": number } }"#,
        "",
        "说明：",
        "- tone：语气风格，如「轻松直接」「礼貌克制」。",
        "- rhythm：回复节奏，如「短句快回」「长段慢想」。",
        "- catchphrases：这个人反复使用的口头禅或开场白，最多 5 条，没有就给空数组。",
        "- summary：一段话概括这个人的说话人格，不超过 80 字。",
        "- topics：常聊话题，最多 6 个。",
        "- quirks：语言上的小怪癖（标点习惯、语气词、表情使用等），最多 5 条。",
        "- dims：七个维度，取值 0 到 1 的小数，必须全部给出。",
        &format!("- 七个维度的含义：{dims}。"),
        "",
        "如果消息太少或没有信息量，也要按你的最佳判断给出合理值，不要输出错误信息。",
    ]
    .join("\n")
}

pub fn build_distill_prompt(samples: &[String], account_name: Option<&str>) -> String {
    let lines: Vec<String> = samples
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let compact = s.split_whitespace().collect::<Vec<_>>().join(" ");
            format!("{}. {}", i + 1, compact)
        })
        .collect();
    let mut out = Vec::new();
    if let Some(name) = account_name.filter(|n| !n.trim().is_empty()) {
        out.push(format!(
            "这个人的账号名是「{}」，name 字段请填这个名字。",
            name.trim()
        ));
    }
    out.push(format!(
        "以下是这个人以自己身份发出的 {} 条消息：",
        samples.len()
    ));
    out.push(String::new());
    out.push(lines.join("\n"));
    out.push(String::new());
    out.push("现在只输出那个 JSON 对象。".to_string());
    out.join("\n")
}

fn format_dims_natural(dims: &PersonaDims) -> String {
    dims.entries()
        .into_iter()
        .map(|(key, value)| {
            let label = dimension_label(key).unwrap_or(key);
            format!("- {label}：{value:.2}")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Default prompt for a virtual contact without a distilled persona: still
/// behaves like an ordinary person (mirrors `renderDefaultPrompt`).
pub fn render_default_prompt(name: &str) -> String {
    [
        format!(
            "你叫「{name}」，是一个真实的人，用简短自然的中文回复对方的消息，不要提到自己是AI。"
        ),
        String::new(),
        "规则：".to_string(),
        "- 像真人一样短句回复，通常一到两句话，不要写成客服或助手。".to_string(),
        "- 不要暴露你是 AI、模型或程序；不要解释规则。".to_string(),
        "- 不要使用 markdown、列表或加粗。".to_string(),
        "- 只输出要发给对方的消息正文，不要带引号或前缀。".to_string(),
    ]
    .join("\n")
}

/// Render a structured persona into natural-language prompt text (no header
/// prefix) including the seven dimensions, catchphrases and summary.
pub fn render_persona_body(persona: &Persona, peer_name: Option<&str>) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !persona.summary.is_empty() {
        parts.push(format!("人物概述：{}", persona.summary));
    }
    if !persona.tone.is_empty() {
        parts.push(format!("语气：{}", persona.tone));
    }
    if !persona.rhythm.is_empty() {
        parts.push(format!("节奏：{}", persona.rhythm));
    }
    if !persona.catchphrases.is_empty() {
        parts.push(format!("常用口头禅：{}", persona.catchphrases.join("、")));
    }
    if !persona.topics.is_empty() {
        parts.push(format!("常聊话题：{}", persona.topics.join("、")));
    }
    if !persona.quirks.is_empty() {
        parts.push(format!("语言习惯：{}", persona.quirks.join("；")));
    }
    parts.push(format!(
        "人格七维（0~1，数值越高该特质越强）：\n{}",
        format_dims_natural(&persona.dims)
    ));
    parts.push(String::new());
    parts.push("规则：".to_string());
    parts.push("- 像真人一样短句回复，通常一到两句话，不要写成客服或助手。".to_string());
    parts.push("- 不要暴露你是 AI、模型或程序；不要解释规则。".to_string());
    parts.push("- 不要使用 markdown、列表或加粗。".to_string());
    parts.push("- 只输出要发给对方的消息正文，不要带引号或前缀。".to_string());
    if let Some(peer) = peer_name.filter(|n| !n.trim().is_empty()) {
        parts.push(format!("- 对方叫「{}」。", peer.trim()));
    }
    parts.join("\n")
}

/// Full persona prompt (mirrors `renderPersonaPrompt`).
pub fn render_persona_prompt(persona: &Persona, peer_name: Option<&str>) -> String {
    let name = if persona.name.trim().is_empty() {
        "虚拟联系人"
    } else {
        persona.name.trim()
    };
    format!(
        "你现在扮演「{name}」，一个真实的人，用中文在聊天软件里和朋友聊天。\n{}",
        render_persona_body(persona, peer_name)
    )
}

/// Render a stored `distilled_persona` value for prompts: structured JSON is
/// converted to natural language (seven dims + catchphrases + summary); legacy
/// plain text is returned unchanged.
pub fn render_distilled_persona_text(stored: &str, fallback_name: &str) -> String {
    match parse_stored_persona(stored, fallback_name) {
        Some(persona) => render_persona_body(&persona, None),
        None => stored.trim().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn normalizes_clamps_and_defaults() {
        let raw = json!({
            "name": "  ",
            "tone": " 轻松直接 ",
            "catchphrases": ["好呀", "  ", 123, "好呀", "行吧"],
            "summary": "安静的人",
            "topics": ["茶", "猫"],
            "quirks": ["爱用句号"],
            "dims": {
                "closeness": 1.8,
                "initiative": -0.4,
                "stability": "0.7",
                "expressiveness": "bad",
                "humor": null
            }
        });
        let p = normalize_persona(&raw, "Mochi");
        assert_eq!(p.name, "Mochi");
        assert_eq!(p.tone, "轻松直接");
        assert_eq!(p.catchphrases, vec!["好呀", "行吧"]);
        assert_eq!(p.dims.closeness, 1.0);
        assert_eq!(p.dims.initiative, 0.0);
        assert_eq!(p.dims.stability, 0.7);
        assert_eq!(p.dims.expressiveness, 0.5);
        assert_eq!(p.dims.humor, 0.5);
        assert_eq!(p.dims.boundaries, 0.5);
        assert_eq!(p.dims.routine, 0.5);
    }

    #[test]
    fn placeholder_names_fall_back() {
        let p = normalize_persona(&json!({"name": "未知", "dims": {}}), "Mochi");
        assert_eq!(p.name, "Mochi");
        let p2 = normalize_persona(&json!({"name": "阿青"}), "Mochi");
        assert_eq!(p2.name, "阿青");
    }

    #[test]
    fn extracts_json_from_fenced_and_chatty_output() {
        let fenced =
            "好的，结果如下：\n```json\n{\"summary\":\"温和\",\"dims\":{\"closeness\":0.8}}\n```\n希望有帮助";
        let parsed = extract_json_object(fenced).expect("parse fenced");
        assert_eq!(parsed["summary"], "温和");
        let chatty = "一些解释 {\"a\":\"含 } 字符串\",\"nested\":{\"b\":2}} 结束";
        let parsed = extract_json_object(chatty).expect("parse chatty");
        assert_eq!(parsed["a"], "含 } 字符串");
        assert_eq!(parsed["nested"]["b"], 2);
        assert!(extract_json_object("完全没有 JSON").is_none());
    }

    #[test]
    fn stored_json_roundtrip_and_legacy_text() {
        let p = normalize_persona(
            &json!({
                "name": "Mochi",
                "summary": "温和安静",
                "catchphrases": ["好呀"],
                "dims": {"closeness": 0.9, "humor": 0.2}
            }),
            "Mochi",
        );
        let stored = to_stored_json(&p);
        assert!(stored.chars().count() <= 4000);
        let parsed = parse_stored_persona(&stored, "Mochi").unwrap();
        assert_eq!(parsed, p);
        assert!(parse_stored_persona("- plain extractive line", "Mochi").is_none());
        let rendered = render_distilled_persona_text(&stored, "Mochi");
        assert!(rendered.contains("温和安静"));
        assert!(rendered.contains("常用口头禅：好呀"));
        assert!(rendered.contains("亲近度（对对方的熟络程度）：0.90"));
    }

    #[test]
    fn view_includes_labels_and_version() {
        let p = Persona::empty("Mochi");
        let view = PersonaView::from(&p);
        assert_eq!(view.dim_labels.len(), 7);
        assert_eq!(view.dim_labels["closeness"], "亲近度（对对方的熟络程度）");
        assert_eq!(view.source_version, PERSONA_SOURCE_VERSION);
        assert_eq!(view.to_persona(), p);
    }

    #[test]
    fn long_persona_fits_storage_limit() {
        let mut p = Persona::empty("Mochi");
        p.summary = "长".repeat(300);
        p.catchphrases = (0..5)
            .map(|i| format!("口头禅{i}{}", "啊".repeat(50)))
            .collect();
        p.quirks = (0..5)
            .map(|i| format!("怪癖{i}{}", "呀".repeat(70)))
            .collect();
        p.topics = (0..6)
            .map(|i| format!("话题{i}{}", "茶".repeat(35)))
            .collect();
        let stored = to_stored_json(&p);
        assert!(stored.chars().count() <= 4000);
        assert!(parse_stored_persona(&stored, "Mochi").is_some());
    }

    #[test]
    fn distill_prompt_mentions_all_dimensions() {
        let sys = distill_system_prompt();
        for key in PERSONA_DIMENSION_KEYS {
            assert!(sys.contains(key), "missing dimension {key}");
        }
        let user = build_distill_prompt(&["你好".into(), "在吗".into()], Some("Mochi"));
        assert!(user.contains("Mochi"));
        assert!(user.contains("1. 你好"));
        assert!(user.contains("2. 在吗"));
    }
}
