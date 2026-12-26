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

pub const TOOLS_WHEN_ALLOWED: &[&str] = &[
    "bash",
    "http_fetch",
    "workspace_read",
    "workspace_write",
    "memory_save",
    "memory_search",
    "reply",
];

#[derive(Debug, Clone)]
pub struct ToolRegistry {
    tools: Vec<ToolSpec>,
}

impl ToolRegistry {
    pub fn default_registry() -> Self {
        let tools = TOOLS_WHEN_ALLOWED
            .iter()
            .map(|name| ToolSpec {
                name: (*name).to_string(),
                description: format!("virtual contact tool: {name}"),
                parameters_schema: serde_json::json!({"type": "object"}),
            })
            .collect();
        Self { tools }
    }

    /// `allow_tools = false` registers no tools at all (spec §9.7).
    pub fn tools_for(&self, allow_tools: bool) -> Vec<ToolSpec> {
        if allow_tools {
            self.tools.clone()
        } else {
            Vec::new()
        }
    }
}

impl Default for ToolRegistry {
    fn default() -> Self {
        Self::default_registry()
    }
}

#[derive(Debug, Clone)]
pub struct ReplyContext {
    pub trigger_id: Uuid,
    pub virtual_contact_id: Uuid,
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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplyGeneration {
    Reply { content: String },
    NoReply { reason: String },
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
    fn tools_are_empty_when_disallowed() {
        let reg = ToolRegistry::default();
        assert!(reg.tools_for(false).is_empty());
        assert_eq!(reg.tools_for(true).len(), TOOLS_WHEN_ALLOWED.len());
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
