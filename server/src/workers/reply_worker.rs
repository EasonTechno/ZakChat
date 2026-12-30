//! Virtual contact reply worker (P2 execution chain).
//!
//! Pipeline per claimed trigger batch:
//! 1. claim `vc_triggers` atomically (`FOR UPDATE SKIP LOCKED`, available_at backoff)
//! 2. serialize per contact with `ContactLock` (Redis `vc:lock:{id}` or process lock),
//!    DB unique index `vc_runs_one_running_per_contact` as second line of defence
//! 3. debounce by `(contact_id, conversation_id)` (default 1500 ms, max 10 messages)
//! 4. re-evaluate policy / tombstone / recall / group reply mode
//! 5. create `vc_runs` lazily on first progress event (so the Stub engine never
//!    leaves fake Run rows), stream events into `vc_run_events`
//! 6. re-check policy/tombstone/recall before writing; persist the `source = 'ai'`
//!    reply with `client_msg_id = run_id` (idempotent) + sync/realtime events
//! 7. persist `memory_save` tool calls as `memories(source = 'ai')` only when
//!    `allow_tools = true`; mark all merged triggers succeeded
//! 8. on engine failure: exponential backoff requeue until `REPLY_MAX_ATTEMPTS`
//!    then mark trigger failed; never write a half reply.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::error::AppResult;
use crate::models::attachment::AttachmentPurpose;
use crate::models::conversation::{Conversation, ConversationType};
use crate::models::message::{Message, MessageContentType, MessageSource};
use crate::models::virtual_contact::{
    Memory, MemorySource, SandboxLogStream, VcRun, VcRunEventKind, VcRunStatus, VcRunView,
    VcTrigger, VcTriggerStatus,
};
use crate::repos::{NewAuditLog, NewSandboxLog};
use crate::services::message::{persist_outgoing, OutgoingInput};
use crate::services::reply::{
    ReplyAttachmentSpec, ReplyContext, ReplyGeneration, ReplyProgressEvent,
};
use crate::services::vc_queue::VcQueueKind;
use crate::services::{effective_policy, make_sync_event, publish_realtime, ResolvedPolicy};
use crate::state::AppState;

pub struct ReplyWorker {
    state: Arc<AppState>,
    worker_id: String,
    batch_size: i64,
    max_attempts: i32,
    lock_timeout_secs: i64,
    poll_interval: Duration,
    debounce: Duration,
    debounce_max_messages: usize,
    debounce_max_wait: Duration,
    retry_base_ms: i64,
    retry_max_ms: i64,
    lock_ttl_secs: i64,
}

#[derive(Debug, Default, Clone)]
struct DrainOutcome {
    run_created: bool,
    events: Vec<ReplyProgressEvent>,
    error: Option<String>,
}

struct ValidTrigger {
    trigger: VcTrigger,
    message: Message,
    policy: ResolvedPolicy,
}

impl ReplyWorker {
    pub fn new(state: Arc<AppState>) -> Self {
        let config = &state.config;
        Self {
            worker_id: format!("reply-{}", Uuid::new_v4()),
            batch_size: config.reply_batch_size,
            max_attempts: config.reply_max_attempts,
            lock_timeout_secs: config.reply_lock_timeout_secs,
            poll_interval: Duration::from_millis(config.reply_poll_interval_ms),
            debounce: Duration::from_millis(config.reply_debounce_ms),
            debounce_max_messages: config.reply_debounce_max_messages.max(1) as usize,
            debounce_max_wait: Duration::from_millis(config.reply_debounce_max_wait_ms),
            retry_base_ms: config.reply_retry_base_ms.max(1),
            retry_max_ms: config.reply_retry_max_ms.max(1),
            lock_ttl_secs: config.vc_contact_lock_ttl_secs.max(1),
            state,
        }
    }

    pub fn with_tuning(
        state: Arc<AppState>,
        worker_id: impl Into<String>,
        batch_size: i64,
        max_attempts: i32,
        lock_timeout_secs: i64,
    ) -> Self {
        let mut worker = Self::new(state);
        worker.worker_id = worker_id.into();
        worker.batch_size = batch_size;
        worker.max_attempts = max_attempts;
        worker.lock_timeout_secs = lock_timeout_secs;
        worker
    }

    pub fn with_debounce(mut self, debounce_ms: u64, max_wait_ms: u64, max_messages: i64) -> Self {
        self.debounce = Duration::from_millis(debounce_ms);
        self.debounce_max_wait = Duration::from_millis(max_wait_ms);
        self.debounce_max_messages = max_messages.max(1) as usize;
        self
    }

    pub fn worker_id(&self) -> &str {
        &self.worker_id
    }

    fn backoff(&self, attempt: i32) -> chrono::Duration {
        let exp = attempt.max(1).saturating_sub(1).min(8) as u32;
        let mut ms = self.retry_base_ms.max(1);
        for _ in 0..exp {
            ms = ms.saturating_mul(4);
            if ms >= self.retry_max_ms {
                ms = self.retry_max_ms;
                break;
            }
        }
        chrono::Duration::milliseconds(ms.min(self.retry_max_ms))
    }

    pub async fn run_once(&self) -> AppResult<usize> {
        self.run_once_at(Utc::now()).await
    }

    pub async fn run_once_at(&self, now: DateTime<Utc>) -> AppResult<usize> {
        let stale_before = now - chrono::Duration::seconds(self.lock_timeout_secs);
        let triggers = self
            .state
            .repos
            .virtual_contacts
            .claim_triggers(self.batch_size, now, stale_before, self.max_attempts)
            .await?;
        let claimed = triggers.len();
        let mut by_contact: Vec<(Uuid, Vec<VcTrigger>)> = Vec::new();
        for trigger in triggers {
            if let Some((_, list)) = by_contact
                .iter_mut()
                .find(|(contact_id, _)| *contact_id == trigger.contact_id)
            {
                list.push(trigger);
            } else {
                by_contact.push((trigger.contact_id, vec![trigger]));
            }
        }
        for (contact_id, triggers) in by_contact {
            let owner = format!("{}:{contact_id}", self.worker_id);
            if !self
                .state
                .contact_lock
                .try_acquire(contact_id, &owner, self.lock_ttl_secs)
                .await
            {
                let retry_at = now + chrono::Duration::seconds(2);
                for trigger in &triggers {
                    self.requeue_one(trigger, "contact_locked", retry_at, now)
                        .await?;
                }
                continue;
            }
            let result = self.process_contact(contact_id, triggers, now).await;
            self.state.contact_lock.release(contact_id, &owner).await;
            if let Err(err) = result {
                tracing::error!(contact_id = %contact_id, error = %err, "reply worker failed to process contact");
            }
        }
        Ok(claimed)
    }

    async fn requeue_one(
        &self,
        trigger: &VcTrigger,
        error_code: &str,
        available_at: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> AppResult<()> {
        self.state
            .repos
            .virtual_contacts
            .requeue_trigger(trigger.id, error_code, available_at, now)
            .await?;
        Ok(())
    }

    async fn mark_trigger(
        &self,
        trigger: &VcTrigger,
        status: VcTriggerStatus,
        skip_reason: Option<&str>,
        run_id: Option<Uuid>,
        error_code: Option<&str>,
        now: DateTime<Utc>,
    ) -> AppResult<()> {
        self.state
            .repos
            .virtual_contacts
            .update_trigger(
                trigger.id,
                status,
                skip_reason.map(|s| s.to_string()),
                run_id,
                error_code.map(|s| s.to_string()),
                now,
            )
            .await?;
        Ok(())
    }

    async fn process_contact(
        &self,
        contact_id: Uuid,
        triggers: Vec<VcTrigger>,
        now: DateTime<Utc>,
    ) -> AppResult<()> {
        let mut by_conv: Vec<(Uuid, Vec<VcTrigger>)> = Vec::new();
        for trigger in triggers {
            if let Some((_, list)) = by_conv
                .iter_mut()
                .find(|(conv_id, _)| *conv_id == trigger.conversation_id)
            {
                list.push(trigger);
            } else {
                by_conv.push((trigger.conversation_id, vec![trigger]));
            }
        }
        for (conversation_id, mut group) in by_conv {
            // Debounce window: wait until the earliest trigger is `debounce`
            // old (capped by max_wait), then claim any triggers that arrived
            // during the window (up to debounce_max_messages in total).
            let mut effective_now = now;
            if !self.debounce.is_zero() && !group.is_empty() {
                group.sort_by_key(|t| (t.created_at, t.id));
                let earliest = group[0].created_at;
                let window = chrono::Duration::from_std(self.debounce).unwrap_or_default();
                let max_wait =
                    chrono::Duration::from_std(self.debounce_max_wait).unwrap_or_default();
                let deadline = (earliest + window).min(earliest + max_wait);
                let wall = Utc::now();
                if deadline > wall {
                    if let Ok(duration) = (deadline - wall).to_std() {
                        tokio::time::sleep(duration).await;
                    }
                    // Advance the effective clock past triggers that arrived
                    // during the debounce window (their available_at uses the
                    // real wall clock).
                    effective_now = Utc::now().max(now);
                }
                let remaining = self.debounce_max_messages.saturating_sub(group.len()) as i64;
                if remaining > 0 {
                    let extra = self
                        .state
                        .repos
                        .virtual_contacts
                        .claim_pending_for_conversation(
                            contact_id,
                            conversation_id,
                            remaining,
                            effective_now,
                        )
                        .await?;
                    group.extend(extra);
                }
            }
            if let Err(err) = self
                .process_conversation(contact_id, conversation_id, group, effective_now)
                .await
            {
                tracing::error!(contact_id = %contact_id, conversation_id = %conversation_id, error = %err, "reply worker conversation processing error");
            }
        }
        Ok(())
    }

    async fn process_conversation(
        &self,
        contact_id: Uuid,
        conversation_id: Uuid,
        triggers: Vec<VcTrigger>,
        now: DateTime<Utc>,
    ) -> AppResult<()> {
        let Some((vuser, vcontact)) = self
            .state
            .repos
            .virtual_contacts
            .find_virtual_contact(contact_id)
            .await?
        else {
            for t in &triggers {
                self.mark_trigger(
                    t,
                    VcTriggerStatus::Skipped,
                    Some("virtual_contact_unavailable"),
                    None,
                    None,
                    now,
                )
                .await?;
            }
            return Ok(());
        };
        if vuser.deleted_at.is_some() {
            for t in &triggers {
                self.mark_trigger(
                    t,
                    VcTriggerStatus::Cancelled,
                    Some("virtual_contact_deleted"),
                    None,
                    None,
                    now,
                )
                .await?;
            }
            return Ok(());
        }
        let Some(conversation) = self
            .state
            .repos
            .conversations
            .find_conversation(conversation_id)
            .await?
        else {
            for t in &triggers {
                self.mark_trigger(
                    t,
                    VcTriggerStatus::Skipped,
                    Some("conversation_unavailable"),
                    None,
                    None,
                    now,
                )
                .await?;
            }
            return Ok(());
        };
        if conversation.conversation_type == ConversationType::Group {
            let active = match conversation.group_id {
                Some(gid) => self
                    .state
                    .repos
                    .groups
                    .find_group(gid)
                    .await?
                    .map(|g| g.deleted_at.is_none())
                    .unwrap_or(false),
                None => false,
            };
            if !active {
                for t in &triggers {
                    self.mark_trigger(
                        t,
                        VcTriggerStatus::Skipped,
                        Some("group_dissolved"),
                        None,
                        None,
                        now,
                    )
                    .await?;
                }
                return Ok(());
            }
        }
        let active_members = self
            .state
            .repos
            .conversations
            .list_members(conversation.id, true)
            .await?;
        if !active_members.iter().any(|m| m.user_id == contact_id) {
            for t in &triggers {
                self.mark_trigger(
                    t,
                    VcTriggerStatus::Skipped,
                    Some("conversation_unavailable"),
                    None,
                    None,
                    now,
                )
                .await?;
            }
            return Ok(());
        }
        // OD-08: a muted virtual contact stops AI replies in the group.
        if conversation.conversation_type == ConversationType::Group {
            if let Some(gid) = conversation.group_id {
                if crate::services::group::is_member_muted(&self.state, gid, contact_id, now)
                    .await?
                {
                    for t in &triggers {
                        self.mark_trigger(
                            t,
                            VcTriggerStatus::Skipped,
                            Some("muted"),
                            None,
                            Some("muted"),
                            now,
                        )
                        .await?;
                    }
                    return Ok(());
                }
            }
        }

        // Validate triggers individually; skip ones that no longer apply.
        let mut valid: Vec<ValidTrigger> = Vec::new();
        for trigger in triggers {
            let Some(message) = self
                .state
                .repos
                .messages
                .find_message(trigger.trigger_message_id)
                .await?
            else {
                self.mark_trigger(
                    &trigger,
                    VcTriggerStatus::Skipped,
                    Some("message_unavailable"),
                    None,
                    None,
                    now,
                )
                .await?;
                continue;
            };
            if message.deleted_at.is_some() {
                self.mark_trigger(
                    &trigger,
                    VcTriggerStatus::Skipped,
                    Some("message_recalled"),
                    None,
                    None,
                    now,
                )
                .await?;
                continue;
            }
            if message.source != MessageSource::User {
                self.mark_trigger(
                    &trigger,
                    VcTriggerStatus::Skipped,
                    Some("message_source_not_user"),
                    None,
                    None,
                    now,
                )
                .await?;
                continue;
            }
            let Some(sender) = self.state.repos.users.find_user(trigger.sender_id).await? else {
                self.mark_trigger(
                    &trigger,
                    VcTriggerStatus::Skipped,
                    Some("requester_unavailable"),
                    None,
                    None,
                    now,
                )
                .await?;
                continue;
            };
            if sender.deleted_at.is_some() || sender.is_virtual {
                self.mark_trigger(
                    &trigger,
                    VcTriggerStatus::Skipped,
                    Some("requester_unavailable"),
                    None,
                    None,
                    now,
                )
                .await?;
                continue;
            }
            if !active_members
                .iter()
                .any(|m| m.user_id == trigger.sender_id)
            {
                self.mark_trigger(
                    &trigger,
                    VcTriggerStatus::Skipped,
                    Some("conversation_unavailable"),
                    None,
                    None,
                    now,
                )
                .await?;
                continue;
            }
            if conversation.conversation_type == ConversationType::Group {
                let mentioned = message.mention_user_ids.contains(&contact_id);
                if vcontact.group_reply_mode == crate::models::group::GroupReplyMode::MentionOnly
                    && !mentioned
                {
                    self.mark_trigger(
                        &trigger,
                        VcTriggerStatus::Skipped,
                        Some("not_mentioned"),
                        None,
                        None,
                        now,
                    )
                    .await?;
                    continue;
                }
            }
            let policy = effective_policy(&self.state, contact_id, trigger.sender_id).await?;
            if !policy.auto_reply {
                self.mark_trigger(
                    &trigger,
                    VcTriggerStatus::Skipped,
                    Some("auto_reply_off"),
                    None,
                    None,
                    now,
                )
                .await?;
                continue;
            }
            valid.push(ValidTrigger {
                trigger,
                message,
                policy,
            });
        }
        if valid.is_empty() {
            return Ok(());
        }
        valid.sort_by_key(|v| (v.message.seq, v.trigger.id));
        let primary = valid.last().expect("valid non-empty");
        let primary_sender_id = primary.trigger.sender_id;
        let primary_policy = primary.policy;
        let trigger_message_ids: Vec<Uuid> =
            valid.iter().map(|v| v.trigger.trigger_message_id).collect();
        let run_id = Uuid::new_v4();
        let tools = self.state.tools.tools_for(primary_policy.allow_tools);
        let memories = self
            .state
            .repos
            .virtual_contacts
            .list_memories_for_context(contact_id, 12)
            .await?;
        let max_seq = valid.iter().map(|v| v.message.seq).max().unwrap_or(0);
        let mut recent = self
            .state
            .repos
            .messages
            .list_messages_before(conversation.id, 0, Some(max_seq + 1), 50)
            .await?;
        recent.reverse();
        let progress_channel = mpsc::channel::<ReplyProgressEvent>(128);
        let (progress_tx, progress_rx) = progress_channel;
        let owner_id = vuser.owner_id.unwrap_or_default();
        let byok = if owner_id.is_nil() {
            None
        } else {
            match self.state.ai.resolved_config(owner_id).await {
                Ok(Some(cfg)) => Some(crate::services::reply::ByokRunConfig {
                    base_url: cfg.base_url,
                    model: cfg.model,
                    api_key: cfg.api_key,
                }),
                Ok(None) => None,
                Err(err) => {
                    tracing::debug!(code = err.code(), "owner byok config unavailable for run");
                    None
                }
            }
        };
        let context = ReplyContext {
            run_id,
            progress: Some(progress_tx),
            trigger_id: primary.trigger.id,
            virtual_contact_id: contact_id,
            owner_id,
            requester_id: primary_sender_id,
            conversation_id: conversation.id,
            group_id: conversation.group_id,
            virtual_contact_name: vuser.display_name.clone(),
            persona: vcontact.persona.clone(),
            distilled_persona: vcontact
                .distilled_persona
                .as_deref()
                .map(|raw| {
                    crate::models::persona::render_distilled_persona_text(raw, &vuser.display_name)
                })
                .filter(|text| !text.trim().is_empty()),
            memories,
            policy: primary_policy,
            tools,
            recent_messages: recent,
            trigger_message: primary.message.clone(),
            group_reply_mode: vcontact.group_reply_mode,
            network_allowlist: vcontact.network_allowlist.clone(),
            byok,
            workspace_files: if primary_policy.allow_tools {
                self.workspace_file_list(contact_id).await
            } else {
                Vec::new()
            },
        };

        let draft_run = VcRun {
            id: run_id,
            contact_id,
            conversation_id: conversation.id,
            group_id: conversation.group_id,
            trigger_message_ids: trigger_message_ids.clone(),
            status: VcRunStatus::Running,
            allow_tools_snapshot: primary_policy.allow_tools,
            auto_reply_snapshot: primary_policy.auto_reply,
            group_reply_mode_snapshot: vcontact.group_reply_mode,
            model: None,
            prompt_tokens: 0,
            completion_tokens: 0,
            output_message_id: None,
            error_code: None,
            error_message: None,
            created_at: now,
            started_at: Some(now),
            finished_at: None,
        };
        let repos = self.state.repos.clone();
        let draft_clone = draft_run.clone();
        let progress_task = tokio::spawn(async move {
            let mut rx = progress_rx;
            let mut outcome = DrainOutcome::default();
            while let Some(event) = rx.recv().await {
                if !outcome.run_created {
                    match repos.virtual_contacts.create_run(draft_clone.clone()).await {
                        Ok(_) => outcome.run_created = true,
                        Err(err) => {
                            outcome.error.get_or_insert(err.to_string());
                        }
                    }
                }
                if outcome.run_created {
                    if let Err(err) = repos
                        .virtual_contacts
                        .append_run_event(run_id, event.kind, event.payload.clone(), now)
                        .await
                    {
                        outcome.error.get_or_insert(err.to_string());
                    }
                    // Mirror thought/tool_call/tool_result/error/final events
                    // into sandbox_logs(stream='pi') so the owner's sandbox log
                    // panel shows the same reasoning/tool trail as the run events.
                    if event.kind != VcRunEventKind::Status {
                        let kind =
                            serde_json::to_value(event.kind).unwrap_or(serde_json::Value::Null);
                        let content = serde_json::json!({
                            "kind": kind,
                            "payload": event.payload,
                        })
                        .to_string();
                        let _ = repos
                            .virtual_contacts
                            .append_sandbox_log(NewSandboxLog {
                                contact_id: draft_clone.contact_id,
                                session_id: None,
                                run_id: Some(run_id),
                                stream: SandboxLogStream::Pi,
                                content: truncate_log_content(&content, 8000),
                                exit_code: None,
                                exec_id: None,
                                created_at: now,
                            })
                            .await;
                    }
                }
                outcome.events.push(event);
            }
            outcome
        });

        let generation = self.state.reply_engine.generate_reply(context).await;
        let mut drain = progress_task.await.unwrap_or_default();

        match generation {
            Err(err) => {
                self.handle_failure(
                    contact_id,
                    &conversation,
                    &valid,
                    &draft_run,
                    drain,
                    &err.to_string(),
                    now,
                )
                .await?;
            }
            Ok(ReplyGeneration::NoReply { reason }) => {
                self.handle_no_reply(contact_id, &valid, &draft_run, drain, &reason, now)
                    .await?;
            }
            Ok(ReplyGeneration::Reply {
                content,
                attachments,
            }) => {
                if let Some(err) = drain.error.clone() {
                    self.handle_failure(
                        contact_id,
                        &conversation,
                        &valid,
                        &draft_run,
                        drain,
                        &format!("run persistence failed: {err}"),
                        now,
                    )
                    .await?;
                    return Ok(());
                }
                if !drain.run_created {
                    match self
                        .state
                        .repos
                        .virtual_contacts
                        .create_run(draft_run.clone())
                        .await
                    {
                        Ok(_) => {
                            drain.run_created = true;
                            self.append_event(
                                run_id,
                                VcRunEventKind::Status,
                                serde_json::json!({"status": "running"}),
                                now,
                            )
                            .await?;
                        }
                        Err(err) => {
                            self.handle_failure(
                                contact_id,
                                &conversation,
                                &valid,
                                &draft_run,
                                drain,
                                &err.to_string(),
                                now,
                            )
                            .await?;
                            return Ok(());
                        }
                    }
                }
                self.handle_reply(
                    contact_id,
                    &conversation,
                    &valid,
                    primary_sender_id,
                    &draft_run,
                    drain,
                    &content,
                    &attachments,
                    now,
                )
                .await?;
            }
        }
        Ok(())
    }

    async fn append_event(
        &self,
        run_id: Uuid,
        kind: VcRunEventKind,
        payload: serde_json::Value,
        now: DateTime<Utc>,
    ) -> AppResult<()> {
        let _ = self
            .state
            .repos
            .virtual_contacts
            .append_run_event(run_id, kind, payload, now)
            .await?;
        Ok(())
    }

    async fn cancel_run(
        &self,
        draft: &VcRun,
        status: VcRunStatus,
        error_code: &str,
        error_message: Option<String>,
        now: DateTime<Utc>,
    ) -> Option<VcRun> {
        let current = self
            .state
            .repos
            .virtual_contacts
            .find_run(draft.contact_id, draft.id)
            .await
            .ok()
            .flatten();
        let mut run = current.unwrap_or_else(|| draft.clone());
        run.status = status;
        run.error_code = Some(error_code.to_string());
        run.error_message = error_message;
        run.finished_at = Some(now);
        let saved = self
            .state
            .repos
            .virtual_contacts
            .save_run(run)
            .await
            .ok()
            .flatten();
        if let Some(run) = saved.as_ref() {
            self.sync_owner_run(&draft.contact_id, run, now).await;
        }
        saved
    }

    async fn handle_no_reply(
        &self,
        contact_id: Uuid,
        valid: &[ValidTrigger],
        draft: &VcRun,
        drain: DrainOutcome,
        reason: &str,
        now: DateTime<Utc>,
    ) -> AppResult<()> {
        let run_id = if drain.run_created {
            let _ = self
                .cancel_run(
                    draft,
                    VcRunStatus::Cancelled,
                    "no_reply",
                    Some(reason.to_string()),
                    now,
                )
                .await;
            Some(draft.id)
        } else {
            None
        };
        for v in valid {
            self.mark_trigger(
                &v.trigger,
                VcTriggerStatus::Skipped,
                Some(reason),
                run_id,
                None,
                now,
            )
            .await?;
        }
        let _ = contact_id;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn handle_failure(
        &self,
        _contact_id: Uuid,
        _conversation: &Conversation,
        valid: &[ValidTrigger],
        draft: &VcRun,
        drain: DrainOutcome,
        error: &str,
        now: DateTime<Utc>,
    ) -> AppResult<()> {
        let code = classify_engine_error(error);
        if drain.run_created {
            let _ = self
                .cancel_run(
                    draft,
                    VcRunStatus::Failed,
                    code,
                    Some(error.to_string()),
                    now,
                )
                .await;
        }
        let failed_run_id = drain.run_created.then_some(draft.id);
        for v in valid {
            if i32::from(v.trigger.attempt) < self.max_attempts {
                let retry_at = now + self.backoff(i32::from(v.trigger.attempt));
                self.requeue_one(&v.trigger, code, retry_at, now).await?;
            } else {
                self.mark_trigger(
                    &v.trigger,
                    VcTriggerStatus::Failed,
                    None,
                    failed_run_id,
                    Some(code),
                    now,
                )
                .await?;
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn handle_reply(
        &self,
        contact_id: Uuid,
        conversation: &Conversation,
        valid: &[ValidTrigger],
        primary_sender_id: Uuid,
        draft: &VcRun,
        mut drain: DrainOutcome,
        content: &str,
        attachments: &[ReplyAttachmentSpec],
        now: DateTime<Utc>,
    ) -> AppResult<()> {
        // Re-check state before writing (policy may have changed while the
        // agent CLI ran; contact/tombstone/recall must cancel the run).
        let cancel_reason: Option<&'static str> = match self
            .state
            .repos
            .virtual_contacts
            .find_virtual_contact(contact_id)
            .await?
        {
            Some((user, _)) if user.deleted_at.is_none() => None,
            _ => Some("virtual_contact_deleted"),
        };
        let cancel_reason = if cancel_reason.is_some() {
            cancel_reason
        } else if conversation.conversation_type == ConversationType::Group {
            let active = match conversation.group_id {
                Some(gid) => self
                    .state
                    .repos
                    .groups
                    .find_group(gid)
                    .await?
                    .map(|g| g.deleted_at.is_none())
                    .unwrap_or(false),
                None => false,
            };
            if active {
                None
            } else {
                Some("group_dissolved")
            }
        } else {
            None
        };
        let current_members = self
            .state
            .repos
            .conversations
            .list_members(conversation.id, true)
            .await?;
        let contact_still_active = current_members.iter().any(|m| m.user_id == contact_id);
        let requester_still_active = current_members
            .iter()
            .any(|m| m.user_id == primary_sender_id);
        let cancel_reason = if cancel_reason.is_some() {
            cancel_reason
        } else if !contact_still_active || !requester_still_active {
            Some("conversation_unavailable")
        } else if conversation.conversation_type == ConversationType::Group {
            match conversation.group_id {
                Some(gid) => {
                    if crate::services::group::is_member_muted(&self.state, gid, contact_id, now)
                        .await?
                    {
                        Some("muted")
                    } else {
                        None
                    }
                }
                None => None,
            }
        } else {
            None
        };
        let cancel_reason = if cancel_reason.is_some() {
            cancel_reason
        } else {
            let policy = effective_policy(&self.state, contact_id, primary_sender_id).await?;
            if policy.auto_reply {
                None
            } else {
                Some("auto_reply_off")
            }
        };
        let mut recalled = false;
        for v in valid {
            match self
                .state
                .repos
                .messages
                .find_message(v.trigger.trigger_message_id)
                .await?
            {
                Some(m) if m.deleted_at.is_none() => {}
                _ => recalled = true,
            }
        }
        let cancel_reason = cancel_reason.or(if recalled {
            Some("message_recalled")
        } else {
            None
        });
        if let Some(reason) = cancel_reason {
            if drain.run_created {
                let _ = self
                    .cancel_run(draft, VcRunStatus::Cancelled, reason, None, now)
                    .await;
            }
            let run_id = drain.run_created.then_some(draft.id);
            for v in valid {
                self.mark_trigger(
                    &v.trigger,
                    VcTriggerStatus::Cancelled,
                    Some(reason),
                    run_id,
                    Some(reason),
                    now,
                )
                .await?;
            }
            return Ok(());
        }

        // Ensure status + final events exist for owner-visible logs.
        self.append_event(
            draft.id,
            VcRunEventKind::Status,
            serde_json::json!({"status": "running"}),
            now,
        )
        .await?;
        if !drain.events.iter().any(|e| e.kind == VcRunEventKind::Final) {
            self.append_event(
                draft.id,
                VcRunEventKind::Final,
                serde_json::json!({"text": content}),
                now,
            )
            .await?;
        }
        let (model, prompt_tokens, completion_tokens) = summarize_tokens(&drain.events);
        let media_allowed = draft.allow_tools_snapshot;
        let mut specs: Vec<ReplyAttachmentSpec> = attachments.to_vec();
        if draft.allow_tools_snapshot {
            for spec in collect_tool_attachment_specs(&drain.events) {
                let duplicate = specs.iter().any(|existing| {
                    existing.attachment_id == spec.attachment_id
                        || (existing.path.is_some() && existing.path == spec.path)
                });
                if !duplicate {
                    specs.push(spec);
                }
            }
        }
        for spec in specs.iter_mut() {
            if spec.caption.is_none() {
                spec.caption = Some(content.chars().take(120).collect());
            }
        }
        let resolved = if specs.is_empty() || !media_allowed {
            Vec::new()
        } else {
            crate::services::reply_media::resolve_reply_attachments(&self.state, contact_id, &specs)
                .await
        };
        let fallback_caption = specs.iter().find_map(|s| {
            s.caption
                .as_deref()
                .map(str::trim)
                .filter(|c| !c.is_empty())
                .map(|c| c.chars().take(500).collect::<String>())
        });
        let caption: Option<String> = {
            let trimmed = content.trim();
            if trimmed.is_empty() {
                fallback_caption
            } else {
                Some(trimmed.chars().take(500).collect())
            }
        };

        // P1-2: empty text + no valid attachments must terminate the trigger
        // (never persist an empty text message / loop on lock timeout).
        if resolved.is_empty() && content.trim().is_empty() {
            self.cleanup_spec_attachments(contact_id, &specs).await;
            if drain.run_created {
                let _ = self
                    .cancel_run(
                        draft,
                        VcRunStatus::Cancelled,
                        "empty_reply",
                        Some("empty_reply".to_string()),
                        now,
                    )
                    .await;
            }
            let run_id = drain.run_created.then_some(draft.id);
            for v in valid {
                self.mark_trigger(
                    &v.trigger,
                    VcTriggerStatus::Skipped,
                    Some("empty_reply"),
                    run_id,
                    Some("empty_reply"),
                    now,
                )
                .await?;
            }
            return Ok(());
        }
        let mut inputs: Vec<OutgoingInput> = Vec::new();
        if resolved.is_empty() {
            inputs.push(OutgoingInput {
                conversation: conversation.clone(),
                active_members: current_members.clone(),
                sender_id: contact_id,
                actor_id: None,
                source: MessageSource::Ai,
                attachment_owner_id: contact_id,
                client_msg_id: draft.id,
                content_type: MessageContentType::Text,
                content: Some(content.to_string()),
                attachment_ids: vec![],
                reply_to_message_id: None,
                mentions: vec![],
                mention_all: false,
                meta: serde_json::json!({
                    "run_id": draft.id,
                    "model": model,
                    "latency_ms": now.signed_duration_since(draft.created_at).num_milliseconds().max(0),
                }),
                now,
            });
        } else {
            let mut image_ids: Vec<Uuid> = Vec::new();
            let mut file_ids: Vec<Uuid> = Vec::new();
            for att in &resolved {
                match att.purpose {
                    AttachmentPurpose::ChatImage => image_ids.push(att.id),
                    _ => file_ids.push(att.id),
                }
            }
            let mut groups: Vec<(MessageContentType, Vec<Uuid>, Option<String>)> = Vec::new();
            if !image_ids.is_empty() {
                groups.push((MessageContentType::Image, image_ids, caption.clone()));
            }
            if !file_ids.is_empty() {
                let group_caption = if groups.is_empty() {
                    caption.clone()
                } else {
                    None
                };
                groups.push((MessageContentType::File, file_ids, group_caption));
            }
            for (idx, (ctype, ids, group_caption)) in groups.into_iter().enumerate() {
                inputs.push(OutgoingInput {
                    conversation: conversation.clone(),
                    active_members: current_members.clone(),
                    sender_id: contact_id,
                    actor_id: None,
                    source: MessageSource::Ai,
                    attachment_owner_id: contact_id,
                    client_msg_id: if idx == 0 { draft.id } else { Uuid::new_v4() },
                    content_type: ctype,
                    content: group_caption,
                    attachment_ids: ids,
                    reply_to_message_id: None,
                    mentions: vec![],
                    mention_all: false,
                    meta: serde_json::json!({
                        "run_id": draft.id,
                        "model": model,
                        "latency_ms": now.signed_duration_since(draft.created_at).num_milliseconds().max(0),
                    }),
                    now,
                });
            }
        }
        let mut persisted: Vec<Message> = Vec::new();
        for input in inputs {
            match persist_outgoing(&self.state, input).await {
                Ok((saved, _view, _created, _recipients)) => persisted.push(saved),
                Err(err) => {
                    // P1-2: persistence failures must never leave the trigger
                    // `running` for infinite lock-timeout reclaims.
                    self.cleanup_resolved_attachments(contact_id, &resolved)
                        .await;
                    let err_code = err.code();
                    let message = err.body(crate::error::current_request_id()).error.message;
                    if err_code == "muted" {
                        if drain.run_created {
                            let _ = self
                                .cancel_run(
                                    draft,
                                    VcRunStatus::Cancelled,
                                    "muted",
                                    Some(message),
                                    now,
                                )
                                .await;
                        }
                        let run_id = drain.run_created.then_some(draft.id);
                        for v in valid {
                            self.mark_trigger(
                                &v.trigger,
                                VcTriggerStatus::Cancelled,
                                Some("muted"),
                                run_id,
                                Some("muted"),
                                now,
                            )
                            .await?;
                        }
                        return Ok(());
                    }
                    self.handle_failure(
                        contact_id,
                        conversation,
                        valid,
                        draft,
                        drain.clone(),
                        &format!("reply persist failed: {err_code}: {message}"),
                        now,
                    )
                    .await?;
                    return Ok(());
                }
            }
        }
        let saved_message = persisted.first().cloned().ok_or_else(|| {
            crate::error::AppError::internal(anyhow::anyhow!("AI reply produced no message"))
        })?;

        let mut run = self
            .state
            .repos
            .virtual_contacts
            .find_run(contact_id, draft.id)
            .await?
            .unwrap_or_else(|| draft.clone());
        run.status = VcRunStatus::Succeeded;
        run.output_message_id = Some(saved_message.id);
        run.model = model;
        run.prompt_tokens = prompt_tokens;
        run.completion_tokens = completion_tokens;
        run.error_code = None;
        run.error_message = None;
        run.finished_at = Some(now);
        let saved_run = self
            .state
            .repos
            .virtual_contacts
            .save_run(run.clone())
            .await?
            .unwrap_or(run);
        for v in valid {
            self.mark_trigger(
                &v.trigger,
                VcTriggerStatus::Succeeded,
                None,
                Some(draft.id),
                None,
                now,
            )
            .await?;
        }
        self.sync_owner_run(&contact_id, &saved_run, now).await;

        // memory_save tool calls -> memories(source = 'ai') only when allow_tools.
        if draft.allow_tools_snapshot {
            self.persist_tool_memories(
                contact_id,
                conversation.id,
                conversation.group_id,
                draft.trigger_message_ids.first().copied(),
                draft.id,
                &drain.events,
                now,
            )
            .await?;
        }
        drain.events.clear();
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn persist_tool_memories(
        &self,
        contact_id: Uuid,
        conversation_id: Uuid,
        group_id: Option<Uuid>,
        trigger_message_id: Option<Uuid>,
        run_id: Uuid,
        events: &[ReplyProgressEvent],
        now: DateTime<Utc>,
    ) -> AppResult<()> {
        for event in events {
            if event.kind != VcRunEventKind::ToolCall {
                continue;
            }
            if event.payload.get("tool").and_then(|v| v.as_str()) != Some("memory_save") {
                continue;
            }
            let Some(args) = event.payload.get("args") else {
                continue;
            };
            let Some(content) = args.get("content").and_then(|v| v.as_str()) else {
                continue;
            };
            let content = content.trim();
            if content.is_empty() || content.chars().count() > 1000 {
                continue;
            }
            let importance = args
                .get("importance")
                .and_then(|v| v.as_i64())
                .unwrap_or(3)
                .clamp(1, 5) as i16;
            let content_hash = crate::services::auth::sha256_hex(&content.to_ascii_lowercase());
            if self
                .state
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
                content: content.to_string(),
                content_hash,
                source: MemorySource::Ai,
                importance,
                source_message_id: trigger_message_id,
                source_conversation_id: Some(conversation_id),
                source_group_id: group_id,
                created_by: None,
                created_at: now,
                updated_at: now,
            };
            let saved = self
                .state
                .repos
                .virtual_contacts
                .insert_memory(memory)
                .await?;
            let actor_id = self
                .state
                .repos
                .virtual_contacts
                .find_virtual_contact(contact_id)
                .await?
                .and_then(|(u, _)| u.owner_id)
                .unwrap_or(contact_id);
            let _ = self
                .state
                .repos
                .virtual_contacts
                .append_audit_log(NewAuditLog {
                    contact_id,
                    actor_id,
                    action: "memory_created".to_string(),
                    detail: serde_json::json!({"memory_id": saved.id, "source": "ai", "run_id": run_id}),
                    created_at: now,
                })
                .await;
            if let Some(owner_id) = self.owner_of(contact_id).await {
                let payload = serde_json::json!({
                    "contact_id": contact_id,
                    "memory_id": saved.id,
                    "action": "created",
                    "source": "ai",
                });
                let ev = make_sync_event(
                    vec![owner_id],
                    "virtual_contact.memory.updated",
                    "virtual_contact",
                    Some(contact_id),
                    None,
                    payload.clone(),
                );
                let _ = self.state.repos.sync.append_events(&[ev], now).await;
                publish_realtime(
                    &self.state,
                    &[owner_id],
                    "virtual_contact.memory.updated",
                    payload,
                    now,
                )
                .await;
            }
        }
        Ok(())
    }

    async fn sync_owner_run(&self, contact_id: &Uuid, run: &VcRun, now: DateTime<Utc>) {
        let Some(owner_id) = self.owner_of(*contact_id).await else {
            return;
        };
        let payload = serde_json::json!({"run": VcRunView::from(run)});
        let event = make_sync_event(
            vec![owner_id],
            "virtual_contact.run.updated",
            "run",
            Some(run.id),
            Some(run.conversation_id),
            payload.clone(),
        );
        let _ = self.state.repos.sync.append_events(&[event], now).await;
        publish_realtime(
            &self.state,
            &[owner_id],
            "virtual_contact.run.updated",
            payload,
            now,
        )
        .await;
    }

    async fn workspace_file_list(&self, contact_id: Uuid) -> Vec<String> {
        let store = self.state.workspace.clone();
        let result = tokio::task::spawn_blocking(move || {
            store.execute_tool(
                contact_id,
                "workspace_list",
                &serde_json::json!({"path": "", "recursive": true}),
            )
        })
        .await
        .unwrap_or(serde_json::Value::Null);
        result
            .pointer("/output/entries")
            .and_then(|v| v.as_array())
            .map(|entries| {
                entries
                    .iter()
                    .filter(|e| e.get("kind").and_then(|k| k.as_str()) == Some("file"))
                    .filter_map(|e| e.get("path").and_then(|p| p.as_str()))
                    .filter(|p| {
                        !p.chars().any(|c| c.is_control())
                            && crate::services::workspace::normalize_rel_path(p)
                                .map(|rel| !rel.is_empty() && rel.len() <= 200)
                                .unwrap_or(false)
                    })
                    .take(30)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    }

    async fn cleanup_spec_attachments(&self, contact_id: Uuid, specs: &[ReplyAttachmentSpec]) {
        let mut ids: Vec<Uuid> = specs.iter().filter_map(|s| s.attachment_id).collect();
        if ids.is_empty() {
            return;
        }
        ids.sort();
        ids.dedup();
        for id in ids {
            if let Ok(Some(att)) = self.state.repos.attachments.find(id).await {
                if att.uploader_id == contact_id {
                    let linked = self
                        .state
                        .repos
                        .attachments
                        .is_linked(id)
                        .await
                        .unwrap_or(true);
                    if !linked {
                        let _ = self
                            .state
                            .repos
                            .attachments
                            .mark_deleted(id, Utc::now())
                            .await;
                    }
                }
            }
        }
    }

    async fn cleanup_resolved_attachments(
        &self,
        contact_id: Uuid,
        resolved: &[crate::models::attachment::Attachment],
    ) {
        for att in resolved {
            if att.uploader_id != contact_id {
                continue;
            }
            let linked = self
                .state
                .repos
                .attachments
                .is_linked(att.id)
                .await
                .unwrap_or(true);
            if !linked {
                let _ = self
                    .state
                    .repos
                    .attachments
                    .mark_deleted(att.id, Utc::now())
                    .await;
            }
        }
    }

    async fn owner_of(&self, contact_id: Uuid) -> Option<Uuid> {
        self.state
            .repos
            .virtual_contacts
            .find_virtual_contact(contact_id)
            .await
            .ok()
            .flatten()
            .and_then(|(u, _)| u.owner_id)
    }

    pub async fn run(self, cancel: CancellationToken) {
        let has_queue = self.state.config.redis_url.is_some();
        loop {
            if has_queue {
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    _ = tokio::time::sleep(self.poll_interval) => {
                        if let Err(err) = self.run_once().await {
                            tracing::error!(error = %err, "reply worker iteration failed");
                        }
                    }
                    messages = self.state.vc_queue.read(VcQueueKind::Trigger, &self.worker_id, 10, 100) => {
                        for message in messages {
                            let _ = self.state.vc_queue.ack(VcQueueKind::Trigger, &message.id).await;
                        }
                        if let Err(err) = self.run_once().await {
                            tracing::error!(error = %err, "reply worker iteration failed");
                        }
                    }
                }
            } else {
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    _ = tokio::time::sleep(self.poll_interval) => {
                        if let Err(err) = self.run_once().await {
                            tracing::error!(error = %err, "reply worker iteration failed");
                        }
                    }
                }
            }
        }
    }
}

/// Extracts attachments published by the `workspace_send_file` tool from the
/// run's tool_result events (successful results only).
fn collect_tool_attachment_specs(events: &[ReplyProgressEvent]) -> Vec<ReplyAttachmentSpec> {
    let mut captions: HashMap<String, String> = HashMap::new();
    for event in events {
        if event.kind != VcRunEventKind::ToolCall {
            continue;
        }
        if event.payload.get("tool").and_then(|v| v.as_str()) != Some("workspace_send_file") {
            continue;
        }
        let Some(id) = event.payload.get("id").and_then(|v| v.as_str()) else {
            continue;
        };
        if let Some(caption) = event
            .payload
            .get("args")
            .and_then(|a| a.get("caption"))
            .and_then(|c| c.as_str())
            .map(str::trim)
            .filter(|c| !c.is_empty())
        {
            captions.insert(id.to_string(), caption.chars().take(200).collect());
        }
    }
    let mut out: Vec<ReplyAttachmentSpec> = Vec::new();
    for event in events {
        if event.kind != VcRunEventKind::ToolResult {
            continue;
        }
        let ok = event
            .payload
            .get("ok")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if !ok {
            continue;
        }
        let tool = event
            .payload
            .get("tool")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if tool != "workspace_send_file" {
            continue;
        }
        let parsed = match event.payload.get("output") {
            Some(serde_json::Value::String(text)) => {
                serde_json::from_str::<serde_json::Value>(text).ok()
            }
            Some(value) => Some(value.clone()),
            None => None,
        };
        let Some(id) = parsed
            .as_ref()
            .and_then(|v| v.get("attachment_id"))
            .and_then(|v| v.as_str())
            .and_then(|s| Uuid::parse_str(s).ok())
        else {
            continue;
        };
        if !out.iter().any(|s| s.attachment_id == Some(id)) {
            let mut spec = ReplyAttachmentSpec::from_attachment_id(id);
            if let Some(call_id) = event.payload.get("id").and_then(|v| v.as_str()) {
                spec.caption = captions.get(call_id).cloned();
            }
            out.push(spec);
        }
    }
    out
}

/// Maps engine/adapter error messages to the contract `error_code` values
/// (`sandbox_unavailable`, `llm_timeout`, `llm_rate_limited`, `llm_error`).
pub fn classify_engine_error(error: &str) -> &'static str {
    let lower = error.to_ascii_lowercase();
    if lower.contains("sandbox") || lower.contains("unavailable") {
        "sandbox_unavailable"
    } else if lower.contains("timed out") || lower.contains("timeout") {
        "llm_timeout"
    } else if lower.contains("rate limit")
        || lower.contains("rate_limit")
        || lower.contains("rate_limited")
        || lower.contains("429")
    {
        "llm_rate_limited"
    } else {
        "llm_error"
    }
}

fn truncate_log_content(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_string();
    }
    let mut cut = max_bytes;
    while cut > 0 && !text.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}…[truncated]", &text[..cut])
}

fn summarize_tokens(events: &[ReplyProgressEvent]) -> (Option<String>, i32, i32) {
    let mut model: Option<String> = None;
    let mut prompt = 0i32;
    let mut completion = 0i32;
    let mut names_by_id: HashMap<String, String> = HashMap::new();
    for event in events {
        match event.kind {
            VcRunEventKind::LlmRequest => {
                if let Some(m) = event.payload.get("model").and_then(|v| v.as_str()) {
                    model = Some(m.to_string());
                }
            }
            VcRunEventKind::LlmResponse => {
                if let Some(p) = event.payload.get("prompt_tokens").and_then(|v| v.as_i64()) {
                    prompt = p as i32;
                }
                if let Some(c) = event
                    .payload
                    .get("completion_tokens")
                    .and_then(|v| v.as_i64())
                {
                    completion = c as i32;
                }
            }
            VcRunEventKind::ToolCall => {
                if let Some(id) = event.payload.get("tool").and_then(|v| v.as_str()) {
                    names_by_id.insert(id.to_string(), String::new());
                }
            }
            _ => {}
        }
    }
    let _ = names_by_id;
    (model, prompt, completion)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_errors_map_to_contract_error_codes() {
        assert_eq!(
            classify_engine_error("pi sandbox unavailable: no such image"),
            "sandbox_unavailable"
        );
        assert_eq!(
            classify_engine_error("pi run timed out after 120000 ms"),
            "llm_timeout"
        );
        assert_eq!(
            classify_engine_error("upstream LLM rate limited the request"),
            "llm_rate_limited"
        );
        assert_eq!(
            classify_engine_error("upstream LLM returned HTTP 500"),
            "llm_error"
        );
    }
}
