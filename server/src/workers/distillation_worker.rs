//! Async persona distillation worker (P2, extended with immortal-skill
//! 7-dimension LLM distillation + debounced auto re-distillation).
//!
//! State machine: `pending -> running -> succeeded | failed` persisted in
//! `persona_distillations`. Input is strictly the creator's own impersonation
//! text messages (`sender_id = contact, source = 'impersonation',
//! actor_id = owner, content_type = 'text', deleted_at IS NULL`) — AI replies
//! (`source = 'ai'`) and friend messages are never read.
//!
//! Distillation calls the owner's unified BYOK key (`AiService`) and requires
//! a structured JSON object with the seven dimensions + quirks + topics +
//! summary; output is schema-validated/clamped and retried on invalid output.
//! On missing key / LLM failure / invalid output the task is marked `failed`
//! with an explicit `error_code` and the previous `distilled_persona` is kept
//! (no fake persona is ever produced).
//!
//! Auto trigger: new `user`/`impersonation` messages upsert a debounced job in
//! `vc_persona_distill_jobs` (`DISTILL_DEBOUNCE_MS`, default 15s). The worker
//! claims due jobs first and creates `trigger_source='auto'`, `mode='apply'`
//! distillations (skipping when no new impersonation samples changed).

use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::error::AppResult;
use crate::models::persona::to_stored_json;
use crate::models::virtual_contact::{DistillationStatus, PersonaDistillation, PolicyValues};
use crate::repos::NewAuditLog;
use crate::services::persona::{distill_persona_with_byok, sample_hash};
use crate::services::vc_queue::VcQueueKind;
use crate::services::{make_sync_event, publish_realtime};
use crate::state::AppState;

pub struct DistillationWorker {
    state: Arc<AppState>,
    worker_id: String,
    batch_size: i64,
    lock_timeout_secs: i64,
    poll_interval: Duration,
    max_attempts: u32,
}

impl DistillationWorker {
    pub fn new(state: Arc<AppState>) -> Self {
        let config = &state.config;
        Self {
            worker_id: format!("distill-{}", uuid::Uuid::new_v4()),
            batch_size: config.distill_batch_size,
            lock_timeout_secs: config.distill_lock_timeout_secs,
            poll_interval: Duration::from_millis(config.distill_poll_interval_ms),
            max_attempts: config.distill_max_attempts.max(1),
            state,
        }
    }

    pub async fn run_once(&self) -> AppResult<usize> {
        self.run_once_at(Utc::now()).await
    }

    /// Processes due auto-distillation jobs, claims pending tasks and runs
    /// them. Returns the number of distillation tasks claimed/processed.
    pub async fn run_once_at(&self, now: DateTime<Utc>) -> AppResult<usize> {
        if let Err(err) = self.process_due_jobs(now).await {
            tracing::error!(error = %err, "distillation worker failed to process auto jobs");
        }
        let stale_before = now - chrono::Duration::seconds(self.lock_timeout_secs);
        let tasks = self
            .state
            .repos
            .virtual_contacts
            .claim_pending_distillations(self.batch_size, now, stale_before)
            .await?;
        let claimed = tasks.len();
        for task in tasks {
            if let Err(err) = self.process(task, now).await {
                tracing::error!(error = %err, "distillation worker failed to process task");
            }
        }
        Ok(claimed)
    }

    /// Public for tests: only processes due debounced auto jobs.
    pub async fn process_due_jobs_at(&self, now: DateTime<Utc>) -> AppResult<usize> {
        self.process_due_jobs(now).await
    }

    async fn process_due_jobs(&self, now: DateTime<Utc>) -> AppResult<usize> {
        let jobs = self
            .state
            .repos
            .virtual_contacts
            .claim_due_distill_jobs(self.batch_size, now)
            .await?;
        let mut created = 0usize;
        for job in jobs {
            let Some((vuser, _vc)) = self
                .state
                .repos
                .virtual_contacts
                .find_virtual_contact(job.contact_id)
                .await?
            else {
                continue;
            };
            if vuser.deleted_at.is_some() {
                continue;
            }
            let owner_id = vuser.owner_id.unwrap_or(job.owner_id);
            let Some(owner) = self.state.repos.users.find_user(owner_id).await? else {
                continue;
            };
            if owner.deleted_at.is_some() {
                continue;
            }
            // Re-check the opt-in switch at consumption time: turning
            // `auto_distill` off must stop already-queued debounce jobs too.
            let auto_distill = self
                .state
                .repos
                .virtual_contacts
                .list_policies(job.contact_id)
                .await?
                .iter()
                .find(|p| p.friend_user_id.is_none())
                .and_then(|p| p.auto_distill)
                .unwrap_or(crate::services::DEFAULT_AUTO_DISTILL);
            if !auto_distill {
                continue;
            }
            // Serialize per contact: skip when a distillation is already pending/running.
            if self
                .state
                .repos
                .virtual_contacts
                .has_running_distillation(job.contact_id)
                .await?
            {
                continue;
            }
            let texts = crate::services::persona::load_distill_samples(
                &self.state.repos,
                job.contact_id,
                owner_id,
            )
            .await?;
            if texts.len() < 3 {
                continue;
            }
            let hash = sample_hash(&texts);
            // Skip redundant LLM calls when the impersonation sample set is
            // unchanged relative to an already-applied distillation.
            let (recent, _) = self
                .state
                .repos
                .virtual_contacts
                .list_distillations(job.contact_id, 5, 0)
                .await?;
            if recent.iter().any(|d| {
                d.status == DistillationStatus::Succeeded
                    && d.sample_hash.as_deref() == Some(hash.as_str())
                    && (d.mode == "apply" || d.applied_at.is_some())
            }) {
                continue;
            }
            let distillation = PersonaDistillation {
                id: Uuid::new_v4(),
                contact_id: job.contact_id,
                requested_by: owner_id,
                mode: "apply".to_string(),
                status: DistillationStatus::Pending,
                message_count: texts.len() as i32,
                sample_hash: Some(hash),
                result_persona: None,
                error_code: None,
                applied_at: None,
                applied_by: None,
                created_at: now,
                started_at: None,
                finished_at: None,
                trigger_source: "auto".to_string(),
                provider: None,
                model: None,
                attempt_count: 0,
            };
            let saved = self
                .state
                .repos
                .virtual_contacts
                .create_distillation(distillation)
                .await?;
            let _ = self
                .state
                .repos
                .virtual_contacts
                .append_audit_log(NewAuditLog {
                    contact_id: job.contact_id,
                    actor_id: owner_id,
                    action: "persona_distill_requested".to_string(),
                    detail: serde_json::json!({
                        "distillation_id": saved.id,
                        "mode": "apply",
                        "auto": true,
                        "message_count": saved.message_count,
                    }),
                    created_at: now,
                })
                .await;
            if let Err(err) = self
                .state
                .vc_queue
                .enqueue(
                    VcQueueKind::Distill,
                    saved.id,
                    serde_json::json!({
                        "v": 1,
                        "distillation_id": saved.id,
                        "contact_id": job.contact_id,
                        "auto": true,
                    }),
                )
                .await
            {
                tracing::warn!(error = %err, distillation_id = %saved.id, "failed to enqueue auto distillation to Redis; DB polling fallback will process it");
            }
            created += 1;
        }
        Ok(created)
    }

    async fn fail(
        &self,
        mut task: PersonaDistillation,
        code: &str,
        message_count: Option<i32>,
        sample_hash_value: Option<String>,
        attempt_count: i32,
        now: DateTime<Utc>,
    ) -> AppResult<()> {
        task.status = DistillationStatus::Failed;
        task.error_code = Some(code.to_string());
        if let Some(count) = message_count {
            task.message_count = count;
        }
        if let Some(hash) = sample_hash_value {
            task.sample_hash = Some(hash);
        }
        task.attempt_count = attempt_count;
        task.finished_at = Some(now);
        let saved = self
            .state
            .repos
            .virtual_contacts
            .save_distillation(task.clone())
            .await?
            .unwrap_or(task);
        let _ = self
            .state
            .repos
            .virtual_contacts
            .append_audit_log(NewAuditLog {
                contact_id: saved.contact_id,
                actor_id: saved.requested_by,
                action: "persona_distill_failed".to_string(),
                detail: serde_json::json!({
                    "distillation_id": saved.id,
                    "error_code": saved.error_code,
                    "auto": saved.trigger_source == "auto",
                }),
                created_at: now,
            })
            .await;
        Ok(())
    }

    async fn process(&self, mut task: PersonaDistillation, now: DateTime<Utc>) -> AppResult<()> {
        // Tombstoned contacts cannot be distilled anymore.
        let contact = self
            .state
            .repos
            .virtual_contacts
            .find_virtual_contact(task.contact_id)
            .await?;
        let Some((vuser, _vc)) = contact.filter(|(u, _)| u.deleted_at.is_none()) else {
            return self
                .fail(task, "virtual_contact_deleted", None, None, 0, now)
                .await;
        };
        let owner_id = vuser.owner_id.unwrap_or(task.requested_by);
        let texts = crate::services::persona::load_distill_samples(
            &self.state.repos,
            task.contact_id,
            owner_id,
        )
        .await?;
        let hash = sample_hash(&texts);
        if texts.len() < 3 {
            return self
                .fail(
                    task,
                    "insufficient_impersonation_samples",
                    Some(texts.len() as i32),
                    Some(hash),
                    0,
                    now,
                )
                .await;
        }

        let outcome = distill_persona_with_byok(
            &self.state.ai,
            owner_id,
            &vuser.display_name,
            &texts,
            self.max_attempts,
        )
        .await;
        let outcome = match outcome {
            Ok(outcome) => outcome,
            Err(err) => {
                // Key-free structured diagnostics: `error_code` alone hides
                // DNS/connect/TLS/HTTP distinctions in worker logs.
                tracing::warn!(
                    distillation_id = %task.id,
                    contact_id = %task.contact_id,
                    owner_id = %owner_id,
                    error_code = err.code,
                    error = %err.message,
                    provider = ?err.provider,
                    model = ?err.model,
                    "persona distillation failed"
                );
                let attempts = if err.code == "invalid_output" {
                    self.max_attempts as i32
                } else {
                    1
                };
                if err.provider.is_some() {
                    task.provider = err.provider.clone();
                }
                if err.model.is_some() {
                    task.model = err.model.clone();
                }
                return self
                    .fail(
                        task,
                        err.code,
                        Some(texts.len() as i32),
                        Some(hash),
                        attempts,
                        now,
                    )
                    .await;
            }
        };

        let stored_json = to_stored_json(&outcome.persona);
        task.status = DistillationStatus::Succeeded;
        task.message_count = texts.len() as i32;
        task.sample_hash = Some(hash);
        task.result_persona = Some(stored_json.clone());
        task.error_code = None;
        task.provider = Some(outcome.provider.clone());
        task.model = Some(outcome.model.clone());
        task.attempt_count = outcome.attempts;
        task.finished_at = Some(now);
        let saved = self
            .state
            .repos
            .virtual_contacts
            .save_distillation(task.clone())
            .await?
            .unwrap_or(task);

        let _ = self
            .state
            .repos
            .virtual_contacts
            .append_audit_log(NewAuditLog {
                contact_id: saved.contact_id,
                actor_id: saved.requested_by,
                action: "persona_distill_completed".to_string(),
                detail: serde_json::json!({
                    "distillation_id": saved.id,
                    "status": saved.status.as_str(),
                    "message_count": saved.message_count,
                    "auto": saved.trigger_source == "auto",
                    "provider": saved.provider,
                    "model": saved.model,
                }),
                created_at: now,
            })
            .await;

        if saved.mode == "apply" {
            self.state
                .repos
                .virtual_contacts
                .apply_distillation(
                    saved.contact_id,
                    saved.id,
                    saved.requested_by,
                    Some(stored_json),
                    now,
                )
                .await?;
            let _ = self
                .state
                .repos
                .virtual_contacts
                .append_audit_log(NewAuditLog {
                    contact_id: saved.contact_id,
                    actor_id: saved.requested_by,
                    action: "persona_distill_apply".to_string(),
                    detail: serde_json::json!({
                        "distillation_id": saved.id,
                        "auto": saved.trigger_source == "auto",
                    }),
                    created_at: now,
                })
                .await;
            if let Some((user_after, vc_after)) = self
                .state
                .repos
                .virtual_contacts
                .find_virtual_contact(saved.contact_id)
                .await?
            {
                let owner = self
                    .state
                    .repos
                    .users
                    .find_user(saved.requested_by)
                    .await?
                    .unwrap_or(vuser);
                let view = crate::services::virtual_contact::build_vc_view(
                    &self.state,
                    &owner,
                    &user_after,
                    &vc_after,
                )
                .await?;
                let payload = serde_json::json!({"virtual_contact": view});
                let event = make_sync_event(
                    vec![owner.id],
                    "virtual_contact.updated",
                    "user",
                    Some(saved.contact_id),
                    None,
                    payload.clone(),
                );
                self.state.repos.sync.append_events(&[event], now).await?;
                publish_realtime(
                    &self.state,
                    &[owner.id],
                    "virtual_contact.updated",
                    payload,
                    now,
                )
                .await;
            }
        }
        Ok(())
    }

    pub async fn run(self, cancel: CancellationToken) {
        let has_queue = self.state.config.redis_url.is_some();
        loop {
            if has_queue {
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    _ = tokio::time::sleep(self.poll_interval) => {
                        if let Err(err) = self.run_once().await {
                            tracing::error!(error = %err, "distillation worker iteration failed");
                        }
                    }
                    messages = self.state.vc_queue.read(VcQueueKind::Distill, &self.worker_id, 5, 100) => {
                        for message in messages {
                            let _ = self.state.vc_queue.ack(VcQueueKind::Distill, &message.id).await;
                        }
                        if let Err(err) = self.run_once().await {
                            tracing::error!(error = %err, "distillation worker iteration failed");
                        }
                    }
                }
            } else {
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    _ = tokio::time::sleep(self.poll_interval) => {
                        if let Err(err) = self.run_once().await {
                            tracing::error!(error = %err, "distillation worker iteration failed");
                        }
                    }
                }
            }
        }
    }
}

#[allow(dead_code)]
fn _unused(_: PolicyValues) {}
