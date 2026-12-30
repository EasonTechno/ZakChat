//! Immortal-skill 7-dimension persona distillation service (BYOK LLM) and
//! auto re-distillation scheduling.

use chrono::{DateTime, Utc};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::error::AppResult;
use crate::models::message::{Message, MessageSource};
use crate::models::persona::{
    build_distill_prompt, distill_system_prompt, extract_json_object, normalize_persona, Persona,
    PERSONA_DIMENSION_KEYS,
};
use crate::models::virtual_contact::PersonaDistillJob;
use crate::repos::Repos;
use crate::services::ai::{AiService, ChatMessage, LlmError, LlmRequest};

/// Errors from the LLM distillation step. `code` is persisted into
/// `persona_distillations.error_code` (stable contract). `provider`/`model` are
/// persisted too when the error happened after the owner's BYOK config was
/// resolved (never contains the API key); `message` is a key-free friendly
/// description used for logging.
#[derive(Debug, Clone)]
pub struct DistillError {
    pub code: &'static str,
    pub message: String,
    pub provider: Option<String>,
    pub model: Option<String>,
}

impl DistillError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            provider: None,
            model: None,
        }
    }

    fn with_target(mut self, provider: &str, model: &str) -> Self {
        self.provider = Some(provider.to_string());
        self.model = Some(model.to_string());
        self
    }

    fn from_llm(err: &LlmError, provider: Option<&str>, model: Option<&str>) -> Self {
        let mut out = Self::new(err.code(), err.friendly_message());
        if let (Some(provider), Some(model)) = (provider, model) {
            out = out.with_target(provider, model);
        }
        out
    }
}

#[derive(Debug, Clone)]
pub struct DistillLlmOutcome {
    pub persona: Persona,
    pub provider: String,
    pub model: String,
    pub attempts: i32,
}

/// Deterministic hash of the impersonation-only sample set (stored as
/// `persona_distillations.sample_hash`). Used to avoid redundant auto
/// re-distillation when no new impersonation samples arrived.
pub fn sample_hash(samples: &[String]) -> String {
    let mut hasher = Sha256::new();
    for sample in samples {
        hasher.update(sample.trim().as_bytes());
        hasher.update(b"\n");
    }
    hex::encode(hasher.finalize())
}

/// Loads persona-distillation samples for a virtual contact.
///
/// Source rules:
/// - reads only `memories.source = 'impersonation'` (creator-authored
///   impersonation content, chronological) — never `source = 'ai'` (AI replies
///   / `memory_save` / auto AI memories cannot feed back into the creator's
///   persona) and never `manual` owner notes (not speech samples);
/// - legacy impersonation messages are backfilled into impersonation memories
///   by migration `20261229000001_vc_memory_source_backfill.sql`, and new
///   impersonation messages are recorded by `services::memory` at persist time.
pub async fn load_distill_samples(
    repos: &Repos,
    contact_id: Uuid,
    _owner_id: Uuid,
) -> AppResult<Vec<String>> {
    let memories = repos
        .virtual_contacts
        .list_impersonation_memories(contact_id)
        .await?;
    Ok(memories
        .into_iter()
        .map(|m| m.content.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect())
}

/// Validates that the model emitted a usable persona object: must be a JSON
/// object with a `dims` object containing at least one recognized dimension.
fn looks_like_persona_output(value: &serde_json::Value) -> bool {
    let Some(obj) = value.as_object() else {
        return false;
    };
    let Some(dims) = obj.get("dims").and_then(|d| d.as_object()) else {
        return false;
    };
    PERSONA_DIMENSION_KEYS
        .iter()
        .any(|key| dims.contains_key(*key))
}

/// Distills a structured 7-dim persona from impersonation-only samples using
/// the owner's BYOK key. Invalid model output is retried up to `max_attempts`;
/// LLM/configuration errors fail fast with explicit codes (never fake data).
pub async fn distill_persona_with_byok(
    ai: &AiService,
    owner_id: Uuid,
    account_name: &str,
    samples: &[String],
    max_attempts: u32,
) -> Result<DistillLlmOutcome, DistillError> {
    if samples.iter().all(|s| s.trim().is_empty()) {
        return Err(DistillError::new(
            "no_impersonation_memories",
            "没有可用于蒸馏的代发文本样本",
        ));
    }
    let config = match ai.resolved_config(owner_id).await {
        Ok(Some(config)) => config,
        Ok(None) => {
            return Err(DistillError::new(
                "ai_not_configured",
                "创建者尚未配置 AI Key，无法蒸馏人格",
            ))
        }
        Err(err) => return Err(DistillError::from_llm(&err, None, None)),
    };
    let provider = config.provider_name();
    let model = config.model.as_str();
    let system_prompt = distill_system_prompt();
    let user_prompt = build_distill_prompt(samples, Some(account_name));
    let request = LlmRequest::new(
        vec![
            ChatMessage::system(system_prompt),
            ChatMessage::user(user_prompt),
        ],
        1600,
    )
    .with_temperature(0.3)
    .with_json(true);

    let attempts = max_attempts.max(1);
    let mut last_error = DistillError::new("invalid_output", "模型返回的人格 JSON 无法解析")
        .with_target(provider, model);
    for attempt in 1..=attempts {
        match ai.client().complete(&config, &request).await {
            Ok(resp) => {
                let Some(parsed) = extract_json_object(&resp.text) else {
                    tracing::warn!(
                        provider,
                        model,
                        attempt,
                        "persona distillation output was not valid JSON; retrying"
                    );
                    last_error =
                        DistillError::new("invalid_output", "模型返回的人格 JSON 无法解析")
                            .with_target(provider, model);
                    continue;
                };
                if !looks_like_persona_output(&parsed) {
                    tracing::warn!(
                        provider,
                        model,
                        attempt,
                        "persona distillation output lacked dims; retrying"
                    );
                    last_error = DistillError::new(
                        "invalid_output",
                        "模型返回的 JSON 缺少有效的 dims 七维字段",
                    )
                    .with_target(provider, model);
                    continue;
                }
                let persona = normalize_persona(&parsed, account_name);
                return Ok(DistillLlmOutcome {
                    persona,
                    provider: provider.to_string(),
                    model: resp
                        .model
                        .filter(|m| !m.trim().is_empty())
                        .unwrap_or_else(|| config.model.clone()),
                    attempts: attempt as i32,
                });
            }
            Err(err) => {
                let distill_err = DistillError::from_llm(&err, Some(provider), Some(model));
                tracing::warn!(
                    provider,
                    model,
                    attempt,
                    error_code = distill_err.code,
                    error = %distill_err.message,
                    network_kind = ?err.network_kind(),
                    upstream_status = ?err.upstream_status(),
                    "persona distillation LLM call failed"
                );
                if matches!(err, LlmError::InvalidResponse) {
                    last_error = distill_err;
                    continue;
                }
                return Err(distill_err);
            }
        }
    }
    Err(last_error)
}

/// Debounced auto re-distillation trigger: called after a new message is
/// persisted (`user` or `impersonation` sources only — AI replies never feed
/// self-reinforcement). Only virtual contacts whose default policy has
/// `auto_distill=true` are enqueued (default false: no job, no model tokens);
/// manual distillation stays available independently. Best-effort: never
/// blocks/fails message sending.
pub async fn schedule_auto_distill_for_message(
    repos: &Repos,
    debounce_ms: u64,
    active_member_ids: &[Uuid],
    message: &Message,
    now: DateTime<Utc>,
) -> AppResult<usize> {
    if !matches!(
        message.source,
        MessageSource::User | MessageSource::Impersonation
    ) {
        return Ok(0);
    }
    let users = repos.users.find_users_by_ids(active_member_ids).await?;
    let mut scheduled = 0usize;
    for user in users
        .into_iter()
        .filter(|u| u.is_virtual && u.deleted_at.is_none())
    {
        let Some(owner_id) = user.owner_id else {
            continue;
        };
        let owner = repos.users.find_user(owner_id).await?;
        if owner.map(|o| o.deleted_at.is_some()).unwrap_or(true) {
            continue;
        }
        let Some((vuser, _)) = repos.virtual_contacts.find_virtual_contact(user.id).await? else {
            continue;
        };
        if vuser.deleted_at.is_some() {
            continue;
        }
        let auto_distill = repos
            .virtual_contacts
            .list_policies(user.id)
            .await?
            .iter()
            .find(|p| p.friend_user_id.is_none())
            .and_then(|p| p.auto_distill)
            .unwrap_or(crate::services::DEFAULT_AUTO_DISTILL);
        if !auto_distill {
            continue;
        }
        let due_at = now + chrono::Duration::milliseconds(debounce_ms as i64);
        let job = PersonaDistillJob {
            contact_id: user.id,
            owner_id,
            due_at,
            created_at: now,
            updated_at: now,
        };
        repos.virtual_contacts.upsert_distill_job(job).await?;
        scheduled += 1;
    }
    Ok(scheduled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_hash_is_stable_and_order_sensitive() {
        let a = vec!["你好".to_string(), "在吗".to_string()];
        let b = vec!["你好".to_string(), "在吗".to_string()];
        let c = vec!["在吗".to_string(), "你好".to_string()];
        assert_eq!(sample_hash(&a), sample_hash(&b));
        assert_ne!(sample_hash(&a), sample_hash(&c));
        assert_eq!(sample_hash(&a).len(), 64);
    }

    #[test]
    fn validates_persona_output_shape() {
        assert!(looks_like_persona_output(&serde_json::json!({
            "dims": {"closeness": 0.5}
        })));
        assert!(!looks_like_persona_output(&serde_json::json!({
            "dims": {}
        })));
        assert!(!looks_like_persona_output(&serde_json::json!({
            "summary": "x"
        })));
        assert!(!looks_like_persona_output(&serde_json::json!([])));
    }
}
