//! Automatic virtual-contact memory extraction from messages.
//!
//! - Creator impersonation messages (`messages.source = 'impersonation'`) are
//!   recorded into the contact's global memory (`contact_id` scoped, never
//!   partitioned by group) with `memories.source = 'impersonation'`.
//! - AI replies (`messages.source = 'ai'`) are recorded with
//!   `memories.source = 'ai'` so they are clearly distinguishable from the
//!   creator's own words and are never fed back into persona distillation.
//! - Extraction is deterministic/rule-based so it works with or without a
//!   BYOK key. Identical content is deduplicated through
//!   `memories(contact_id, content_hash)` and each source is bounded to the
//!   newest [`AUTO_MEMORY_MAX_PER_SOURCE`] entries.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::error::AppResult;
use crate::models::message::{Message, MessageContentType};
use crate::models::virtual_contact::{Memory, MemorySource};
use crate::repos::NewAuditLog;
use crate::services::{make_sync_event, publish_realtime};
use crate::state::AppState;

/// Maximum auto-recorded memories kept per `(contact_id, source)`.
pub const AUTO_MEMORY_MAX_PER_SOURCE: i64 = 200;
/// Maximum characters stored per memory row (matches the DB CHECK 1..=1000).
pub const MEMORY_CONTENT_MAX_CHARS: usize = 1000;

/// Splits long text into bounded chunks (never drops content). Short messages
/// yield a single trimmed chunk.
pub fn split_memory_chunks(content: &str) -> Vec<String> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= MEMORY_CONTENT_MAX_CHARS {
        return vec![trimmed.to_string()];
    }
    let mut chunks = Vec::new();
    let mut idx = 0usize;
    while idx < chars.len() {
        let end = (idx + MEMORY_CONTENT_MAX_CHARS).min(chars.len());
        let chunk: String = chars[idx..end].iter().collect();
        let chunk = chunk.trim();
        if !chunk.is_empty() {
            chunks.push(chunk.to_string());
        }
        idx = end;
    }
    chunks
}

/// Records one newly persisted text message as a memory entry when its source
/// is `impersonation` or `ai`. User/system messages are ignored.
///
/// Returns the newly inserted memories (deduplicated ones are skipped).
/// Failures are returned so callers can decide whether to log-and-continue
/// (message persistence must not be lost because memory extraction failed).
pub async fn record_message_memory(
    state: &AppState,
    contact_id: Uuid,
    message: &Message,
    source: MemorySource,
    importance: i16,
    now: DateTime<Utc>,
) -> AppResult<Vec<Memory>> {
    if !matches!(source, MemorySource::Impersonation | MemorySource::Ai) {
        return Ok(Vec::new());
    }
    if message.deleted_at.is_some() || message.content_type != MessageContentType::Text {
        return Ok(Vec::new());
    }
    let Some(content) = message.content.as_deref() else {
        return Ok(Vec::new());
    };
    let chunks = split_memory_chunks(content);
    if chunks.is_empty() {
        return Ok(Vec::new());
    }

    let owner_id = state
        .repos
        .users
        .find_user(contact_id)
        .await?
        .and_then(|u| u.owner_id);
    let importance = importance.clamp(1, 5);
    let source_label = match source {
        MemorySource::Manual => "manual",
        MemorySource::Impersonation => "impersonation",
        MemorySource::Ai => "ai",
    };

    let mut inserted = Vec::new();
    for chunk in chunks {
        let content_hash = crate::services::auth::sha256_hex(&chunk.to_ascii_lowercase());
        if state
            .repos
            .virtual_contacts
            .find_memory_by_hash(contact_id, &content_hash)
            .await?
            .is_some()
        {
            continue;
        }
        let memory = Memory {
            id: Uuid::new_v4(),
            contact_id,
            content: chunk,
            content_hash,
            source,
            importance,
            source_message_id: Some(message.id),
            source_conversation_id: Some(message.conversation_id),
            source_group_id: message.group_id,
            created_by: None,
            created_at: now,
            updated_at: now,
        };
        let saved = state.repos.virtual_contacts.insert_memory(memory).await?;
        inserted.push(saved);
    }

    // Bound automatic memory growth per contact/source.
    let _ = state
        .repos
        .virtual_contacts
        .prune_memories(contact_id, source, AUTO_MEMORY_MAX_PER_SOURCE)
        .await?;

    if !inserted.is_empty() {
        if let Some(owner_id) = owner_id {
            for memory in &inserted {
                let _ = state
                    .repos
                    .virtual_contacts
                    .append_audit_log(NewAuditLog {
                        contact_id,
                        actor_id: owner_id,
                        action: "memory_created".to_string(),
                        detail: serde_json::json!({
                            "memory_id": memory.id,
                            "source": source_label,
                            "auto": true,
                            "message_id": message.id,
                        }),
                        created_at: now,
                    })
                    .await;
                let payload = serde_json::json!({
                    "contact_id": contact_id,
                    "memory_id": memory.id,
                    "action": "created",
                    "source": source_label,
                });
                let ev = make_sync_event(
                    vec![owner_id],
                    "virtual_contact.memory.updated",
                    "virtual_contact",
                    Some(contact_id),
                    None,
                    payload.clone(),
                );
                let _ = state.repos.sync.append_events(&[ev], now).await;
                publish_realtime(
                    state,
                    &[owner_id],
                    "virtual_contact.memory.updated",
                    payload,
                    now,
                )
                .await;
            }
        }
    }
    Ok(inserted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_chunks_bounds_length_without_dropping_text() {
        assert!(split_memory_chunks("   ").is_empty());
        assert_eq!(split_memory_chunks(" hello "), vec!["hello".to_string()]);
        let long = "字".repeat(2500);
        let chunks = split_memory_chunks(&long);
        assert_eq!(chunks.len(), 3);
        assert!(chunks
            .iter()
            .all(|c| c.chars().count() <= MEMORY_CONTENT_MAX_CHARS));
        let joined: String = chunks.concat();
        assert_eq!(joined.chars().count(), 2500);
    }
}
