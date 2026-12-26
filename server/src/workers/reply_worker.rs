//! Virtual contact reply worker: consumes `vc_triggers`, calls the configured
//! `ReplyEngine` and writes AI messages back into the authoritative stream.

use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::error::AppResult;
use crate::models::message::MessageContentType;
use crate::models::message::MessageSource;
use crate::models::virtual_contact::{
    VcRun, VcRunEventKind, VcRunStatus, VcRunView, VcTrigger, VcTriggerStatus,
};
use crate::services::message::{persist_outgoing, OutgoingInput};
use crate::services::reply::{ReplyContext, ReplyGeneration};
use crate::services::{effective_policy, make_sync_event, publish_realtime};
use crate::state::AppState;

pub struct ReplyWorker {
    state: Arc<AppState>,
    #[allow(dead_code)]
    worker_id: String,
    batch_size: i64,
    max_attempts: i32,
    lock_timeout_secs: i64,
    poll_interval: Duration,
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
        let poll_interval = Duration::from_millis(state.config.reply_poll_interval_ms);
        Self {
            state,
            worker_id: worker_id.into(),
            batch_size,
            max_attempts,
            lock_timeout_secs,
            poll_interval,
        }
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
            .claim_triggers(self.batch_size, now, stale_before)
            .await?;
        let claimed = triggers.len();
        for trigger in triggers {
            if let Err(err) = self.process_trigger(&trigger, now).await {
                tracing::error!(trigger_id = %trigger.id, error = %err, "reply worker failed to process trigger");
            }
        }
        Ok(claimed)
    }

    async fn skip(&self, trigger: &VcTrigger, reason: &str, now: DateTime<Utc>) -> AppResult<()> {
        self.state
            .repos
            .virtual_contacts
            .update_trigger(
                trigger.id,
                VcTriggerStatus::Skipped,
                Some(reason.to_string()),
                None,
                None,
                now,
            )
            .await?;
        Ok(())
    }

    async fn fail_or_retry(
        &self,
        trigger: &VcTrigger,
        error_code: &str,
        now: DateTime<Utc>,
    ) -> AppResult<()> {
        if i32::from(trigger.attempt) < self.max_attempts {
            self.state
                .repos
                .virtual_contacts
                .requeue_trigger(trigger.id, error_code, now)
                .await?;
        } else {
            self.state
                .repos
                .virtual_contacts
                .update_trigger(
                    trigger.id,
                    VcTriggerStatus::Failed,
                    None,
                    None,
                    Some(error_code.to_string()),
                    now,
                )
                .await?;
        }
        Ok(())
    }

    async fn process_trigger(&self, trigger: &VcTrigger, now: DateTime<Utc>) -> AppResult<()> {
        let Some((vuser, vcontact)) = self
            .state
            .repos
            .virtual_contacts
            .find_virtual_contact(trigger.contact_id)
            .await?
        else {
            return self.skip(trigger, "virtual_contact_unavailable", now).await;
        };
        if vuser.deleted_at.is_some() {
            self.state
                .repos
                .virtual_contacts
                .update_trigger(
                    trigger.id,
                    VcTriggerStatus::Cancelled,
                    Some("virtual_contact_deleted".into()),
                    None,
                    None,
                    now,
                )
                .await?;
            return Ok(());
        }
        let Some(conversation) = self
            .state
            .repos
            .conversations
            .find_conversation(trigger.conversation_id)
            .await?
        else {
            return self.skip(trigger, "conversation_unavailable", now).await;
        };
        if conversation.conversation_type == crate::models::conversation::ConversationType::Group {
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
                return self.skip(trigger, "group_dissolved", now).await;
            }
        }
        let Some(trigger_message) = self
            .state
            .repos
            .messages
            .find_message(trigger.trigger_message_id)
            .await?
        else {
            return self.skip(trigger, "message_unavailable", now).await;
        };
        if trigger_message.deleted_at.is_some() {
            return self.skip(trigger, "message_recalled", now).await;
        }
        let active_members = self
            .state
            .repos
            .conversations
            .list_members(conversation.id, true)
            .await?;
        if !active_members
            .iter()
            .any(|m| m.user_id == trigger.sender_id)
            || !active_members
                .iter()
                .any(|m| m.user_id == trigger.contact_id)
        {
            return self.skip(trigger, "conversation_unavailable", now).await;
        }
        let Some(requester) = self.state.repos.users.find_user(trigger.sender_id).await? else {
            return self.skip(trigger, "requester_unavailable", now).await;
        };
        if requester.deleted_at.is_some() || requester.is_virtual {
            return self.skip(trigger, "requester_unavailable", now).await;
        }
        let policy = effective_policy(&self.state, trigger.contact_id, trigger.sender_id).await?;
        if !policy.auto_reply {
            return self.skip(trigger, "auto_reply_off", now).await;
        }
        let tools = self.state.tools.tools_for(policy.allow_tools);
        let memories = self
            .state
            .repos
            .virtual_contacts
            .list_memories_for_context(trigger.contact_id, 12)
            .await?;
        let mut recent = self
            .state
            .repos
            .messages
            .list_messages_before(conversation.id, 0, Some(trigger_message.seq + 1), 50)
            .await?;
        recent.reverse();
        let context = ReplyContext {
            trigger_id: trigger.id,
            virtual_contact_id: vuser.id,
            owner_id: vuser.owner_id.unwrap_or_default(),
            requester_id: trigger.sender_id,
            conversation_id: conversation.id,
            group_id: conversation.group_id,
            persona: vcontact.persona.clone(),
            distilled_persona: vcontact.distilled_persona.clone(),
            memories,
            policy,
            tools,
            recent_messages: recent,
            trigger_message: trigger_message.clone(),
            group_reply_mode: vcontact.group_reply_mode,
        };
        match self.state.reply_engine.generate_reply(context).await {
            Ok(ReplyGeneration::NoReply { reason }) => self.skip(trigger, &reason, now).await,
            Ok(ReplyGeneration::Reply { content }) => {
                let content = content.trim().to_string();
                if content.is_empty() {
                    return self.skip(trigger, "empty_reply", now).await;
                }
                self.write_reply(
                    trigger,
                    &conversation,
                    &active_members,
                    &content,
                    vcontact.group_reply_mode,
                    policy,
                    now,
                )
                .await
            }
            Err(err) => {
                tracing::warn!(trigger_id = %trigger.id, error = %err, "reply engine failed");
                self.fail_or_retry(trigger, "internal_error", now).await
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn write_reply(
        &self,
        trigger: &VcTrigger,
        conversation: &crate::models::conversation::Conversation,
        active_members: &[crate::models::conversation::ConversationMember],
        content: &str,
        group_reply_mode: crate::models::group::GroupReplyMode,
        policy: crate::services::ResolvedPolicy,
        now: DateTime<Utc>,
    ) -> AppResult<()> {
        let run_id = Uuid::new_v4();
        let mut run = VcRun {
            id: run_id,
            contact_id: trigger.contact_id,
            conversation_id: conversation.id,
            group_id: conversation.group_id,
            trigger_message_ids: vec![trigger.trigger_message_id],
            status: VcRunStatus::Running,
            allow_tools_snapshot: policy.allow_tools,
            auto_reply_snapshot: policy.auto_reply,
            group_reply_mode_snapshot: group_reply_mode,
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
        if let Err(err) = self
            .state
            .repos
            .virtual_contacts
            .create_run(run.clone())
            .await
        {
            tracing::warn!(error = %err, "create_run failed; retrying trigger");
            return self.fail_or_retry(trigger, "run_not_finished", now).await;
        }
        self.state
            .repos
            .virtual_contacts
            .append_run_event(
                run.id,
                VcRunEventKind::Status,
                serde_json::json!({"status": "running"}),
                now,
            )
            .await?;
        let input = OutgoingInput {
            conversation: conversation.clone(),
            active_members: active_members.to_vec(),
            sender_id: trigger.contact_id,
            actor_id: None,
            source: MessageSource::Ai,
            attachment_owner_id: trigger.contact_id,
            client_msg_id: run_id,
            content_type: MessageContentType::Text,
            content: Some(content.to_string()),
            attachment_ids: vec![],
            reply_to_message_id: None,
            mentions: vec![],
            meta: serde_json::json!({"run_id": run_id, "model": "p1_stub_engine", "latency_ms": 0}),
            now,
        };
        match persist_outgoing(&self.state, input).await {
            Ok((saved, _view, _created, _)) => {
                self.state
                    .repos
                    .virtual_contacts
                    .append_run_event(
                        run.id,
                        VcRunEventKind::Final,
                        serde_json::json!({"text": content}),
                        now,
                    )
                    .await?;
                run.status = VcRunStatus::Succeeded;
                run.output_message_id = Some(saved.id);
                run.finished_at = Some(now);
                let saved_run = self.state.repos.virtual_contacts.save_run(run).await?;
                self.state
                    .repos
                    .virtual_contacts
                    .update_trigger(
                        trigger.id,
                        VcTriggerStatus::Succeeded,
                        None,
                        Some(run_id),
                        None,
                        now,
                    )
                    .await?;
                if let Some(r) = saved_run {
                    let view = VcRunView::from(&r);
                    let payload = serde_json::json!({"run": view});
                    if let Some(owner_id) = self.owner_of(trigger.contact_id).await {
                        let event = make_sync_event(
                            vec![owner_id],
                            "virtual_contact.run.updated",
                            "run",
                            Some(run_id),
                            Some(conversation.id),
                            payload.clone(),
                        );
                        self.state.repos.sync.append_events(&[event], now).await?;
                        publish_realtime(
                            &self.state,
                            &[owner_id],
                            "virtual_contact.run.updated",
                            payload,
                            now,
                        )
                        .await;
                    }
                }
                Ok(())
            }
            Err(err) => {
                tracing::error!(error = %err, "failed to persist AI reply message");
                run.status = VcRunStatus::Failed;
                run.error_code = Some("internal_error".into());
                run.error_message = Some(err.to_string());
                run.finished_at = Some(now);
                let _ = self.state.repos.virtual_contacts.save_run(run).await;
                self.fail_or_retry(trigger, "internal_error", now).await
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
        loop {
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
