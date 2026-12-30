use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::models::group::GroupReplyMode;
use crate::models::persona::PersonaView;
use crate::models::user::UserSummary;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "policy_scope", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum PolicyScope {
    Default,
    Friend,
}

/// Row of `virtual_contacts` (tombstone lives on `users.deleted_at`).
#[derive(Debug, Clone, FromRow)]
pub struct VirtualContact {
    pub user_id: Uuid,
    pub persona: String,
    pub distilled_persona: Option<String>,
    pub tagline: String,
    pub greeting: String,
    pub group_reply_mode: GroupReplyMode,
    pub sandbox_image: Option<String>,
    pub network_allowlist: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct VirtualContactPolicy {
    pub id: Uuid,
    pub contact_id: Uuid,
    pub scope: PolicyScope,
    pub friend_user_id: Option<Uuid>,
    pub auto_reply: Option<bool>,
    pub allow_tools: Option<bool>,
    /// Default scope only: auto-accept incoming friend requests on behalf of the
    /// virtual contact (false by default; requests stay pending for owner review).
    pub auto_accept_friends: Option<bool>,
    /// Default scope only: automatic debounced persona re-distillation after new
    /// messages/impersonations (false by default; manual triggers always work).
    pub auto_distill: Option<bool>,
    pub updated_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "memory_source", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum MemorySource {
    Manual,
    Impersonation,
    Ai,
}

#[derive(Debug, Clone, FromRow)]
pub struct Memory {
    pub id: Uuid,
    pub contact_id: Uuid,
    pub content: String,
    pub content_hash: String,
    pub source: MemorySource,
    pub importance: i16,
    pub source_message_id: Option<Uuid>,
    pub source_conversation_id: Option<Uuid>,
    pub source_group_id: Option<Uuid>,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "distillation_status", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum DistillationStatus {
    Pending,
    Running,
    Succeeded,
    Failed,
}

impl DistillationStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            DistillationStatus::Pending => "pending",
            DistillationStatus::Running => "running",
            DistillationStatus::Succeeded => "succeeded",
            DistillationStatus::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct PersonaDistillation {
    pub id: Uuid,
    pub contact_id: Uuid,
    pub requested_by: Uuid,
    pub mode: String,
    pub status: DistillationStatus,
    pub message_count: i32,
    pub sample_hash: Option<String>,
    pub result_persona: Option<String>,
    pub error_code: Option<String>,
    pub applied_at: Option<DateTime<Utc>>,
    pub applied_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
    /// `manual` (API triggered) or `auto` (debounced after new messages).
    pub trigger_source: String,
    /// LLM provider/model used for this distillation (None when failed before a call).
    pub provider: Option<String>,
    pub model: Option<String>,
    /// Number of LLM attempts made (invalid-output retry increments this).
    pub attempt_count: i32,
}

/// Row of `vc_persona_distill_jobs`: debounced per-contact automatic
/// re-distillation queue (`due_at` resets on every new message).
#[derive(Debug, Clone, FromRow)]
pub struct PersonaDistillJob {
    pub contact_id: Uuid,
    pub owner_id: Uuid,
    pub due_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "vc_run_status", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum VcRunStatus {
    Pending,
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, FromRow)]
pub struct VcRun {
    pub id: Uuid,
    pub contact_id: Uuid,
    pub conversation_id: Uuid,
    pub group_id: Option<Uuid>,
    pub trigger_message_ids: Vec<Uuid>,
    pub status: VcRunStatus,
    pub allow_tools_snapshot: bool,
    pub auto_reply_snapshot: bool,
    pub group_reply_mode_snapshot: GroupReplyMode,
    pub model: Option<String>,
    pub prompt_tokens: i32,
    pub completion_tokens: i32,
    pub output_message_id: Option<Uuid>,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "vc_trigger_status", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum VcTriggerStatus {
    Queued,
    Running,
    Succeeded,
    Failed,
    Skipped,
    Cancelled,
}

#[derive(Debug, Clone, FromRow)]
pub struct VcTrigger {
    pub id: Uuid,
    pub contact_id: Uuid,
    pub conversation_id: Uuid,
    pub group_id: Option<Uuid>,
    pub trigger_message_id: Uuid,
    pub sender_id: Uuid,
    pub status: VcTriggerStatus,
    pub skip_reason: Option<String>,
    pub run_id: Option<Uuid>,
    pub attempt: i16,
    pub error_code: Option<String>,
    /// Earliest time this trigger may be claimed (backoff / lock retry).
    pub available_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "vc_run_event_kind", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum VcRunEventKind {
    Status,
    Thought,
    LlmRequest,
    LlmResponse,
    ToolCall,
    ToolResult,
    Error,
    Final,
}

#[derive(Debug, Clone, FromRow)]
pub struct VcRunEvent {
    pub run_id: Uuid,
    pub seq: i32,
    pub kind: VcRunEventKind,
    pub payload: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "sandbox_session_status", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum SandboxSessionStatus {
    Starting,
    Running,
    Stopped,
    Failed,
    Removed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "sandbox_stop_reason", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum SandboxStopReason {
    Idle,
    Manual,
    Restart,
    ContactDeleted,
    ImageUpgrade,
    Error,
}

#[derive(Debug, Clone, FromRow)]
pub struct SandboxSession {
    pub id: Uuid,
    pub contact_id: Uuid,
    pub container_id: Option<String>,
    pub container_name: String,
    pub image: String,
    pub status: SandboxSessionStatus,
    pub stop_reason: Option<SandboxStopReason>,
    pub started_at: DateTime<Utc>,
    pub last_active_at: DateTime<Utc>,
    pub stopped_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "sandbox_log_stream", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum SandboxLogStream {
    Stdout,
    Stderr,
    Exec,
    Pi,
    System,
}

#[derive(Debug, Clone, FromRow)]
pub struct SandboxLog {
    pub id: i64,
    pub contact_id: Uuid,
    pub session_id: Option<Uuid>,
    pub run_id: Option<Uuid>,
    pub stream: SandboxLogStream,
    pub content: String,
    pub exit_code: Option<i32>,
    pub exec_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// API DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PolicyValues {
    pub auto_reply: bool,
    pub allow_tools: bool,
    #[serde(default)]
    pub auto_accept_friends: bool,
    /// Opt-in automatic persona re-distillation after new message/impersonation
    /// samples (default false; manual distillation remains available).
    #[serde(default)]
    pub auto_distill: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PovStartConversationRequest {
    pub user_id: Uuid,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct FriendPolicyValues {
    pub auto_reply: Option<bool>,
    pub allow_tools: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VirtualContactView {
    pub user: UserSummary,
    pub owner_id: Option<Uuid>,
    pub persona: Option<String>,
    pub distilled_persona: Option<String>,
    /// Structured 7-dim view of `distilled_persona` (owner only; None for
    /// legacy plain-text distillation results).
    pub distilled_persona_data: Option<PersonaView>,
    pub tagline: String,
    pub greeting: String,
    pub group_reply_mode: GroupReplyMode,
    pub is_owner: bool,
    pub policy: Option<PolicyValues>,
    pub distilling: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VirtualContactListResponse {
    pub items: Vec<VirtualContactView>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FriendPolicyView {
    pub friend: UserSummary,
    pub auto_reply: Option<bool>,
    pub allow_tools: Option<bool>,
    pub effective_auto_reply: bool,
    pub effective_allow_tools: bool,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoliciesResponse {
    pub contact_id: Uuid,
    pub default: PolicyValues,
    pub overrides: Vec<FriendPolicyView>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateVirtualContactRequest {
    pub display_name: String,
    pub avatar_attachment_id: Option<Uuid>,
    #[serde(default)]
    pub bio: Option<String>,
    pub persona: String,
    #[serde(default)]
    pub tagline: Option<String>,
    #[serde(default)]
    pub greeting: Option<String>,
    #[serde(default)]
    pub group_reply_mode: Option<GroupReplyMode>,
    #[serde(default)]
    pub policy: Option<PolicyValues>,
}

fn double_option<'de, D, T>(de: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(de).map(Some)
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct UpdateVirtualContactRequest {
    pub display_name: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub avatar_attachment_id: Option<Option<Uuid>>,
    pub bio: Option<String>,
    pub persona: Option<String>,
    pub tagline: Option<String>,
    pub greeting: Option<String>,
    pub group_reply_mode: Option<GroupReplyMode>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ImpersonateRequest {
    pub client_msg_id: Uuid,
    pub conversation_id: Uuid,
    pub content_type: crate::models::message::MessageContentType,
    pub content: Option<String>,
    #[serde(default)]
    pub attachment_ids: Vec<Uuid>,
    pub reply_to_message_id: Option<Uuid>,
    /// Impersonation never supports `@全体成员` (always rejected with 403).
    #[serde(default)]
    pub mention_all: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryView {
    pub id: Uuid,
    pub contact_id: Uuid,
    pub content: String,
    pub source: MemorySource,
    pub importance: i16,
    pub source_message_id: Option<Uuid>,
    pub source_conversation_id: Option<Uuid>,
    pub source_group_id: Option<Uuid>,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<&Memory> for MemoryView {
    fn from(m: &Memory) -> Self {
        Self {
            id: m.id,
            contact_id: m.contact_id,
            content: m.content.clone(),
            source: m.source,
            importance: m.importance,
            source_message_id: m.source_message_id,
            source_conversation_id: m.source_conversation_id,
            source_group_id: m.source_group_id,
            created_by: m.created_by,
            created_at: m.created_at,
            updated_at: m.updated_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryListResponse {
    pub items: Vec<MemoryView>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateMemoryRequest {
    pub content: String,
    pub importance: Option<i16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClearMemoriesResponse {
    pub contact_id: Uuid,
    pub deleted_count: u64,
    pub cleared_at: DateTime<Utc>,
    pub source: Option<MemorySource>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct MemoryListQuery {
    pub source: Option<MemorySource>,
    pub q: Option<String>,
    pub limit: Option<i64>,
    pub cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DistillationView {
    pub id: Uuid,
    pub contact_id: Uuid,
    pub requested_by: Uuid,
    pub mode: String,
    pub status: DistillationStatus,
    pub trigger_source: String,
    pub message_count: i32,
    pub result_persona: Option<String>,
    /// Structured 7-dim persona (dims + labels + summary + catchphrases + topics
    /// + quirks + source_version) parsed from `result_persona`.
    pub persona: Option<PersonaView>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub attempt_count: i32,
    pub error_code: Option<String>,
    /// Friendly key-free Chinese explanation for `error_code` (null on success).
    /// Derived at read time so older rows get readable errors without a migration.
    pub error_message: Option<String>,
    pub applied_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
}

/// Maps a persisted distillation `error_code` to a friendly Chinese message
/// safe to show in clients (no keys, no internal identifiers).
pub fn distillation_error_message(code: &str) -> String {
    match code {
        "ai_not_configured" => "创建者尚未配置 AI Key，无法蒸馏人格".to_string(),
        "ai_config_secret_not_configured" => {
            "服务端未配置 AI_CONFIG_SECRET，暂无法读取 AI Key".to_string()
        }
        "ai_config_unreadable" => "已保存的 AI Key 无法解密，请重新填写".to_string(),
        "ai_config_invalid" => "AI 配置无效（provider / base_url / model）".to_string(),
        "invalid_api_key" => {
            "模型服务认证失败（invalid_api_key），请检查 API Key 是否正确".to_string()
        }
        "provider_http_400" => {
            "模型服务拒绝请求（provider_http_400），请检查模型名称/参数/Base URL".to_string()
        }
        "provider_http_error" => "模型服务返回错误（provider_http_error），请稍后重试".to_string(),
        "network_timeout" => {
            "请求模型服务超时（network_timeout），请检查网络或稍后重试".to_string()
        }
        "network_error" => {
            "无法连接到模型服务（network_error），请检查 Base URL 或服务端网络出口".to_string()
        }
        "rate_limited" => "模型服务请求过于频繁（rate_limited），请稍后重试".to_string(),
        "invalid_response" => {
            "模型服务返回了无法解析的内容（invalid_response），请稍后重试".to_string()
        }
        "invalid_output" => {
            "模型返回的人格 JSON 不符合七维结构（invalid_output），已重试仍失败".to_string()
        }
        "insufficient_impersonation_samples" => {
            "代发文本样本不足 3 条，无法蒸馏人格（insufficient_impersonation_samples）".to_string()
        }
        "no_impersonation_memories" => {
            "没有可用于蒸馏的代发文本样本（no_impersonation_memories）".to_string()
        }
        "virtual_contact_deleted" => {
            "虚拟联系人已注销，无法蒸馏（virtual_contact_deleted）".to_string()
        }
        other => format!("人格蒸馏失败（{other}）"),
    }
}

impl From<&PersonaDistillation> for DistillationView {
    fn from(d: &PersonaDistillation) -> Self {
        let persona = d
            .result_persona
            .as_deref()
            .and_then(|raw| crate::models::persona::parse_stored_persona(raw, ""))
            .map(|p| PersonaView::from(&p));
        let error_message = d.error_code.as_deref().map(distillation_error_message);
        Self {
            id: d.id,
            contact_id: d.contact_id,
            requested_by: d.requested_by,
            mode: d.mode.clone(),
            status: d.status,
            trigger_source: d.trigger_source.clone(),
            message_count: d.message_count,
            result_persona: d.result_persona.clone(),
            persona,
            provider: d.provider.clone(),
            model: d.model.clone(),
            attempt_count: d.attempt_count,
            error_code: d.error_code.clone(),
            error_message,
            applied_at: d.applied_at,
            created_at: d.created_at,
            started_at: d.started_at,
            finished_at: d.finished_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DistillationListResponse {
    pub items: Vec<DistillationView>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateDistillationRequest {
    pub mode: Option<String>,
    /// Force an immediate fresh distillation (cancels any pending auto job).
    #[serde(default)]
    pub force: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApplyDistillationRequest {
    pub mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcRunView {
    pub id: Uuid,
    pub contact_id: Uuid,
    pub conversation_id: Uuid,
    pub group_id: Option<Uuid>,
    pub trigger_message_ids: Vec<Uuid>,
    pub status: VcRunStatus,
    pub allow_tools_snapshot: bool,
    pub auto_reply_snapshot: bool,
    pub group_reply_mode_snapshot: GroupReplyMode,
    pub model: Option<String>,
    pub prompt_tokens: i32,
    pub completion_tokens: i32,
    pub output_message_id: Option<Uuid>,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
}

impl From<&VcRun> for VcRunView {
    fn from(r: &VcRun) -> Self {
        Self {
            id: r.id,
            contact_id: r.contact_id,
            conversation_id: r.conversation_id,
            group_id: r.group_id,
            trigger_message_ids: r.trigger_message_ids.clone(),
            status: r.status,
            allow_tools_snapshot: r.allow_tools_snapshot,
            auto_reply_snapshot: r.auto_reply_snapshot,
            group_reply_mode_snapshot: r.group_reply_mode_snapshot,
            model: r.model.clone(),
            prompt_tokens: r.prompt_tokens,
            completion_tokens: r.completion_tokens,
            output_message_id: r.output_message_id,
            error_code: r.error_code.clone(),
            error_message: r.error_message.clone(),
            created_at: r.created_at,
            started_at: r.started_at,
            finished_at: r.finished_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcRunListResponse {
    pub items: Vec<VcRunView>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcRunEventView {
    pub run_id: Uuid,
    pub seq: i32,
    pub kind: VcRunEventKind,
    pub payload: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

impl From<&VcRunEvent> for VcRunEventView {
    fn from(e: &VcRunEvent) -> Self {
        Self {
            run_id: e.run_id,
            seq: e.seq,
            kind: e.kind,
            payload: e.payload.clone(),
            created_at: e.created_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcRunEventListResponse {
    pub items: Vec<VcRunEventView>,
    pub next_after_seq: Option<i32>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SandboxStatusView {
    pub contact_id: Uuid,
    pub session_id: Option<Uuid>,
    pub container_name: String,
    pub image: Option<String>,
    pub status: String,
    pub stop_reason: Option<SandboxStopReason>,
    pub started_at: Option<DateTime<Utc>>,
    pub last_active_at: Option<DateTime<Utc>>,
    pub stopped_at: Option<DateTime<Utc>>,
    pub idle_timeout_seconds: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SandboxLogView {
    pub id: i64,
    pub contact_id: Uuid,
    pub session_id: Option<Uuid>,
    pub run_id: Option<Uuid>,
    pub stream: SandboxLogStream,
    pub content: String,
    pub exit_code: Option<i32>,
    pub exec_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

impl From<&SandboxLog> for SandboxLogView {
    fn from(l: &SandboxLog) -> Self {
        Self {
            id: l.id,
            contact_id: l.contact_id,
            session_id: l.session_id,
            run_id: l.run_id,
            stream: l.stream,
            content: l.content.clone(),
            exit_code: l.exit_code,
            exec_id: l.exec_id,
            created_at: l.created_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SandboxLogListResponse {
    pub items: Vec<SandboxLogView>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SandboxExecRequest {
    pub command: String,
    pub timeout_ms: Option<i64>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct SandboxLogsQuery {
    pub session_id: Option<Uuid>,
    pub stream: Option<SandboxLogStream>,
    pub after_id: Option<i64>,
    pub limit: Option<i64>,
}
