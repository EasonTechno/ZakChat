//! Virtual contact AI execution contracts (P1: trait + stub).

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::models::message::Message;
use crate::models::virtual_contact::Memory;
use crate::services::ResolvedPolicy;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub parameters_schema: serde_json::Value,
}

/// Always available (conversation + memory only) regardless of `allow_tools`.
pub const BASELINE_TOOL_NAMES: &[&str] = &["memory_search", "reply"];

/// Registered only when the effective policy has `allow_tools = true`.
pub const CAPABILITY_TOOL_NAMES: &[&str] = &[
    "bash",
    "http_fetch",
    "workspace_list",
    "workspace_read",
    "workspace_write",
    "workspace_edit",
    "workspace_mkdir",
    "workspace_move",
    "workspace_delete",
    "workspace_search",
    "workspace_stat",
    "workspace_send_file",
    "memory_save",
];

#[derive(Debug, Clone)]
pub struct ToolRegistry {
    tools: Vec<ToolSpec>,
}

impl ToolRegistry {
    pub fn default_registry() -> Self {
        let tools = BASELINE_TOOL_NAMES
            .iter()
            .chain(CAPABILITY_TOOL_NAMES.iter())
            .map(|name| ToolSpec {
                name: (*name).to_string(),
                description: default_tool_description(name),
                parameters_schema: default_tool_schema(name),
            })
            .collect();
        Self { tools }
    }

    /// `allow_tools = false` exposes only the baseline conversation/memory
    /// tools (`memory_search`, `reply`); capability tools (bash/http_fetch/
    /// workspace_*/memory_save) are never registered. `allow_tools = true`
    /// exposes the full set (spec §9.7 + architecture §6.2).
    pub fn tools_for(&self, allow_tools: bool) -> Vec<ToolSpec> {
        if allow_tools {
            self.tools.clone()
        } else {
            self.tools
                .iter()
                .filter(|t| BASELINE_TOOL_NAMES.contains(&t.name.as_str()))
                .cloned()
                .collect()
        }
    }

    pub fn baseline_tools(&self) -> Vec<ToolSpec> {
        self.tools_for(false)
    }
}

fn default_tool_description(name: &str) -> String {
    match name {
        "workspace_send_file" => {
            "把工作区中的图片/文件作为附件随回复发送到当前会话（path 为工作区相对路径；图片会按 image 消息发送，其他按 file 消息发送）".to_string()
        }
        "reply" => "发送最终回复文本（可附工作区附件路径列表）".to_string(),
        "memory_save" => "保存值得长期记住的稳定事实或偏好".to_string(),
        "memory_search" => "检索长期记忆".to_string(),
        _ => format!("assistant tool: {name}"),
    }
}

fn default_tool_schema(name: &str) -> serde_json::Value {
    match name {
        "memory_search" => serde_json::json!({
            "type": "object",
            "properties": { "query": { "type": "string" }, "limit": { "type": "integer" } },
            "required": ["query"]
        }),
        "reply" => serde_json::json!({
            "type": "object",
            "properties": {
                "text": { "type": "string" },
                "attachments": {
                    "type": "array",
                    "description": "optional workspace files to send as attachments",
                    "items": {
                        "type": "object",
                        "properties": {
                            "path": { "type": "string" },
                            "caption": { "type": "string" }
                        },
                        "required": ["path"]
                    }
                }
            },
            "required": ["text"]
        }),
        "bash" => serde_json::json!({
            "type": "object",
            "properties": { "command": { "type": "string" } },
            "required": ["command"]
        }),
        "http_fetch" => serde_json::json!({
            "type": "object",
            "properties": { "url": { "type": "string" }, "method": { "type": "string" } },
            "required": ["url"]
        }),
        "workspace_list" => serde_json::json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "relative directory path (empty = workspace root)" },
                "recursive": { "type": "boolean" }
            }
        }),
        "workspace_read" => serde_json::json!({
            "type": "object",
            "properties": {
                "path": { "type": "string" },
                "offset": { "type": "integer", "minimum": 0 },
                "length": { "type": "integer", "minimum": 0 },
                "range": {
                    "type": "object",
                    "properties": {
                        "offset": { "type": "integer", "minimum": 0 },
                        "length": { "type": "integer", "minimum": 0 }
                    }
                }
            },
            "required": ["path"]
        }),
        "workspace_write" => serde_json::json!({
            "type": "object",
            "properties": {
                "path": { "type": "string" },
                "content": { "type": "string" },
                "append": { "type": "boolean" }
            },
            "required": ["path", "content"]
        }),
        "workspace_edit" => serde_json::json!({
            "type": "object",
            "properties": {
                "path": { "type": "string" },
                "old": { "type": "string" },
                "new": { "type": "string" },
                "replace_all": { "type": "boolean" }
            },
            "required": ["path", "old", "new"]
        }),
        "workspace_mkdir" => serde_json::json!({
            "type": "object",
            "properties": { "path": { "type": "string" } },
            "required": ["path"]
        }),
        "workspace_move" => serde_json::json!({
            "type": "object",
            "properties": {
                "from": { "type": "string" },
                "to": { "type": "string" },
                "overwrite": { "type": "boolean" }
            },
            "required": ["from", "to"]
        }),
        "workspace_delete" => serde_json::json!({
            "type": "object",
            "properties": {
                "path": { "type": "string" },
                "permanent": { "type": "boolean", "description": "false (default) moves the file to .trash" }
            },
            "required": ["path"]
        }),
        "workspace_search" => serde_json::json!({
            "type": "object",
            "properties": {
                "query": { "type": "string" },
                "glob": { "type": "string", "description": "optional path glob such as **/*.md" }
            },
            "required": ["query"]
        }),
        "workspace_stat" => serde_json::json!({
            "type": "object",
            "properties": { "path": { "type": "string" } },
            "required": ["path"]
        }),
        "workspace_send_file" => serde_json::json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "workspace-relative file path to send as the reply attachment" },
                "caption": { "type": "string", "description": "optional caption (defaults to the reply text)" }
            },
            "required": ["path"]
        }),
        "memory_save" => serde_json::json!({
            "type": "object",
            "properties": {
                "content": { "type": "string" },
                "importance": { "type": "integer", "minimum": 1, "maximum": 5 }
            },
            "required": ["content"]
        }),
        _ => serde_json::json!({"type": "object"}),
    }
}

/// Progress event streamed by a `ReplyEngine` while a Run executes (persisted
/// into `vc_run_events` for owner-visible thought/tool logs).
#[derive(Debug, Clone)]
pub struct ReplyProgressEvent {
    pub kind: crate::models::virtual_contact::VcRunEventKind,
    pub payload: serde_json::Value,
}

impl Default for ToolRegistry {
    fn default() -> Self {
        Self::default_registry()
    }
}

/// Per-run creator BYOK credentials resolved by the worker. They are carried
/// only in host memory and registered with the host gateway for the run
/// (`POST /internal/sandbox/v1/run-key`); they are never serialized into the
/// sandbox request or logs. `Debug` redacts the key.
#[derive(Clone)]
pub struct ByokRunConfig {
    pub base_url: String,
    pub model: String,
    pub api_key: String,
}

impl std::fmt::Debug for ByokRunConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ByokRunConfig")
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("api_key", &"<redacted>")
            .finish()
    }
}

#[derive(Debug, Clone)]
pub struct ReplyContext {
    /// Pre-allocated `vc_runs.id`; used as the AI message `client_msg_id`.
    pub run_id: Uuid,
    /// Optional sink for thought/tool progress events (persisted by the worker).
    pub progress: Option<tokio::sync::mpsc::Sender<ReplyProgressEvent>>,
    pub trigger_id: Uuid,
    pub virtual_contact_id: Uuid,
    /// Virtual contact display name (used by BYOK/prompt construction).
    pub virtual_contact_name: String,
    pub owner_id: Uuid,
    pub requester_id: Uuid,
    pub conversation_id: Uuid,
    pub group_id: Option<Uuid>,
    pub persona: String,
    pub distilled_persona: Option<String>,
    pub memories: Vec<Memory>,
    pub policy: ResolvedPolicy,
    pub tools: Vec<ToolSpec>,
    pub recent_messages: Vec<Message>,
    pub trigger_message: Message,
    pub group_reply_mode: crate::models::group::GroupReplyMode,
    /// Per-contact `virtual_contacts.network_allowlist` (merged into the
    /// short-lived SANDBOX_TOKEN claims).
    pub network_allowlist: Vec<String>,
    /// Creator's BYOK config for this run (host-only; registered with the
    /// gateway out-of-band, never sent into the sandbox).
    pub byok: Option<ByokRunConfig>,
    /// Workspace-relative file paths the reply engine may send as attachments
    /// (`allow_tools = true` only; used by the BYOK structured reply prompt).
    pub workspace_files: Vec<String>,
}

/// Attachment reference produced by a reply engine (workspace path or an
/// already-uploaded attachment owned by the contact). The worker resolves it
/// into a real attachment row (uploading workspace bytes when needed).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct ReplyAttachmentSpec {
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub attachment_id: Option<Uuid>,
    #[serde(default)]
    pub caption: Option<String>,
}

impl ReplyAttachmentSpec {
    pub fn from_path(path: impl Into<String>) -> Self {
        Self {
            path: Some(path.into()),
            attachment_id: None,
            caption: None,
        }
    }
    pub fn from_attachment_id(id: Uuid) -> Self {
        Self {
            path: None,
            attachment_id: Some(id),
            caption: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplyGeneration {
    Reply {
        content: String,
        attachments: Vec<ReplyAttachmentSpec>,
    },
    NoReply {
        reason: String,
    },
}

/// Parses an optional structured reply payload from model/agent final text.
///
/// Plain text is returned unchanged with no attachments. When the text is a
/// JSON object `{"text":"...","attachments":[{"path":"..."} | {"attachment_id":"..."} , ...]}`
/// (or `content` instead of `text`), the text and attachment specs are
/// extracted. Only recognized attachment entries are kept (max 9).
pub fn parse_reply_output(text: &str) -> (String, Vec<ReplyAttachmentSpec>) {
    let raw = text.trim();
    let looks_json = raw.starts_with('{') || raw.starts_with("```");
    if looks_json {
        if let Some(value) = crate::models::persona::extract_json_object(raw) {
            if let Some(obj) = value.as_object() {
                let text_value = obj
                    .get("text")
                    .and_then(|v| v.as_str())
                    .or_else(|| obj.get("content").and_then(|v| v.as_str()));
                if let Some(text_value) = text_value {
                    let mut specs = Vec::new();
                    if let Some(items) = obj.get("attachments").and_then(|v| v.as_array()) {
                        for item in items.iter().take(9) {
                            let spec = match item {
                                serde_json::Value::String(path) => {
                                    let p = path.trim();
                                    (!p.is_empty()).then(|| ReplyAttachmentSpec::from_path(p))
                                }
                                serde_json::Value::Object(map) => {
                                    let caption = map
                                        .get("caption")
                                        .and_then(|v| v.as_str())
                                        .map(str::trim)
                                        .filter(|s| !s.is_empty())
                                        .map(|s| s.chars().take(200).collect::<String>());
                                    let path = map
                                        .get("path")
                                        .and_then(|v| v.as_str())
                                        .map(str::trim)
                                        .filter(|s| !s.is_empty());
                                    let attachment_id = map
                                        .get("attachment_id")
                                        .and_then(|v| v.as_str())
                                        .and_then(|s| Uuid::parse_str(s.trim()).ok());
                                    if path.is_none() && attachment_id.is_none() {
                                        None
                                    } else {
                                        Some(ReplyAttachmentSpec {
                                            path: path.map(str::to_string),
                                            attachment_id,
                                            caption,
                                        })
                                    }
                                }
                                _ => None,
                            };
                            if let Some(spec) = spec {
                                specs.push(spec);
                            }
                        }
                    }
                    return (text_value.to_string(), specs);
                }
            }
        }
    }
    (text.to_string(), Vec::new())
}

#[derive(Debug, thiserror::Error)]
#[error("reply engine error: {0}")]
pub struct ReplyEngineError(pub String);

#[async_trait]
pub trait ReplyEngine: Send + Sync {
    async fn generate_reply(
        &self,
        context: ReplyContext,
    ) -> Result<ReplyGeneration, ReplyEngineError>;
}

/// P1 default: never fabricates a reply; the trigger is marked skipped.
pub struct StubReplyEngine;

#[async_trait]
impl ReplyEngine for StubReplyEngine {
    async fn generate_reply(
        &self,
        _context: ReplyContext,
    ) -> Result<ReplyGeneration, ReplyEngineError> {
        Ok(ReplyGeneration::NoReply {
            reason: "reply_engine_not_configured: AI runtime arrives in P2".to_string(),
        })
    }
}

#[derive(Debug, Clone)]
pub struct DistillInput {
    pub messages: Vec<Message>,
}

#[derive(Debug, Clone)]
pub struct DistillOutput {
    pub result_persona: String,
    pub message_count: i32,
}

/// P1 deterministic extractive distiller (P2 swaps in the sandbox LLM).
pub trait PersonaDistiller: Send + Sync {
    fn distill(&self, input: &DistillInput) -> DistillOutput;
}

pub struct ExtractivePersonaDistiller;

impl PersonaDistiller for ExtractivePersonaDistiller {
    fn distill(&self, input: &DistillInput) -> DistillOutput {
        let mut lines = Vec::new();
        for msg in &input.messages {
            if let Some(content) = msg.content.as_deref() {
                let t = content.trim();
                if !t.is_empty() {
                    lines.push(format!("- {t}"));
                }
            }
        }
        let mut result = String::new();
        for line in &lines {
            if result.chars().count() + line.chars().count() + 1 > 4_000 {
                break;
            }
            result.push_str(line);
            result.push('\n');
        }
        DistillOutput {
            result_persona: result.trim_end().to_string(),
            message_count: input.messages.len() as i32,
        }
    }
}

/// Build a reply task wrapper used by tests for timestamps.
#[allow(dead_code)]
pub fn _ts(_: DateTime<Utc>) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn baseline_tools_only_when_disallowed() {
        let reg = ToolRegistry::default();
        let baseline: Vec<String> = reg.tools_for(false).into_iter().map(|t| t.name).collect();
        assert_eq!(
            baseline,
            vec!["memory_search".to_string(), "reply".to_string()]
        );
        let all: Vec<String> = reg.tools_for(true).into_iter().map(|t| t.name).collect();
        assert_eq!(
            all.len(),
            BASELINE_TOOL_NAMES.len() + CAPABILITY_TOOL_NAMES.len()
        );
        for capability in CAPABILITY_TOOL_NAMES {
            assert!(all.contains(&capability.to_string()));
            assert!(!baseline.contains(&capability.to_string()));
        }
    }

    #[test]
    fn extractive_distiller_builds_bounded_persona() {
        let now = Utc::now();
        let msg = |i: usize| Message {
            id: Uuid::new_v4(),
            conversation_id: Uuid::new_v4(),
            group_id: None,
            seq: i as i64,
            client_msg_id: Uuid::new_v4(),
            sender_id: Some(Uuid::new_v4()),
            source: crate::models::message::MessageSource::Impersonation,
            actor_id: Some(Uuid::new_v4()),
            content_type: crate::models::message::MessageContentType::Text,
            content: Some(format!("line {i}")),
            reply_to_message_id: None,
            mention_user_ids: vec![],
            meta: serde_json::json!({}),
            edited_at: None,
            deleted_at: None,
            delete_kind: None,
            deleted_by: None,
            created_at: now,
        };
        let out = ExtractivePersonaDistiller.distill(&DistillInput {
            messages: vec![msg(1), msg(2)],
        });
        assert_eq!(out.message_count, 2);
        assert!(out.result_persona.contains("- line 1"));
        assert!(out.result_persona.contains("- line 2"));
        assert!(out.result_persona.chars().count() <= 4_000);
    }
}
