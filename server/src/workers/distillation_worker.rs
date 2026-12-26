//! Async persona distillation worker (P2).
//!
//! State machine: `pending -> running -> succeeded | failed` persisted in
//! `persona_distillations`. Input is strictly the owner's own impersonation
//! text messages (`sender_id = contact, source = 'impersonation',
//! actor_id = owner, content_type = 'text', deleted_at IS NULL`) — AI replies
//! (`source = 'ai'`) and friend messages are never read. `mode = 'apply'`
//! writes `virtual_contacts.distilled_persona` + `applied_at/by` when the
//! worker finishes; `mode = 'preview'` only returns `result_persona` and can be
//! applied later via `POST .../persona/distillations/{id}/apply`.
//!
//! P2 still uses the deterministic `ExtractivePersonaDistiller`; the
//! `PersonaDistiller` trait can be swapped for an LLM-backed implementation.

use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use tokio_util::sync::CancellationToken;

use crate::error::AppResult;
use crate::models::virtual_contact::{DistillationStatus, PersonaDistillation, PolicyValues};
use crate::repos::NewAuditLog;
use crate::services::reply::{DistillInput, ExtractivePersonaDistiller, PersonaDistiller};
use crate::services::vc_queue::VcQueueKind;
use crate::services::{make_sync_event, publish_realtime};
use crate::state::AppState;

pub struct DistillationWorker {
    state: Arc<AppState>,
    worker_id: String,
    batch_size: i64,
    lock_timeout_secs: i64,
    poll_interval: Duration,
}

impl DistillationWorker {
    pub fn new(state: Arc<AppState>) -> Self {
        let config = &state.config;
        Self {
            worker_id: format!("distill-{}", uuid::Uuid::new_v4()),
            batch_size: config.distill_batch_size,
            lock_timeout_secs: config.distill_lock_timeout_secs,
            poll_interval: Duration::from_millis(config.distill_poll_interval_ms),
            state,
        }
    }

    pub async fn run_once(&self) -> AppResult<usize> {
        self.run_once_at(Utc::now()).await
    }

    pub async fn run_once_at(&self, now: DateTime<Utc>) -> AppResult<usize> {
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

    async fn process(&self, mut task: PersonaDistillation, now: DateTime<Utc>) -> AppResult<()> {
        // Tombstoned contacts cannot be distilled anymore.
        let contact = self
            .state
            .repos
            .virtual_contacts
            .find_virtual_contact(task.contact_id)
            .await?;
        let Some((vuser, _vc)) = contact.filter(|(u, _)| u.deleted_at.is_none()) else {
            task.status = DistillationStatus::Failed;
            task.error_code = Some("virtual_contact_deleted".into());
            task.finished_at = Some(now);
            self.state
                .repos
                .virtual_contacts
                .save_distillation(task)
                .await?;
            return Ok(());
        };
        let messages = self
            .state
            .repos
            .messages
            .list_impersonation_text_messages(task.contact_id, task.requested_by)
            .await?;
        if messages.len() < 3 {
            task.status = DistillationStatus::Failed;
            task.error_code = Some("insufficient_impersonation_samples".into());
            task.message_count = messages.len() as i32;
            task.finished_at = Some(now);
            self.state
                .repos
                .virtual_contacts
                .save_distillation(task)
                .await?;
            return Ok(());
        }
        let output = ExtractivePersonaDistiller.distill(&DistillInput { messages });
        task.status = DistillationStatus::Succeeded;
        task.message_count = output.message_count;
        task.sample_hash = Some(crate::services::auth::sha256_hex(&output.result_persona));
        task.result_persona = Some(output.result_persona.clone());
        task.error_code = None;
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
                    Some(output.result_persona.clone()),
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
                    detail: serde_json::json!({"distillation_id": saved.id, "auto": true}),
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
