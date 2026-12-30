//! HTTP handlers: thin adapters from axum extractors to `services::*`.

use std::sync::Arc;

use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::header::{
    CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_TYPE, ETAG, IF_NONE_MATCH,
};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::Json;
use chrono::Utc;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::models::ai::{
    AiConfigTestResponse, AiConfigView, PutAiConfigRequest, SuggestionsRequest, SuggestionsResponse,
};
use crate::models::attachment::{
    AttachmentView, CompleteUploadRequest, CreateUploadRequest, CreateUploadResponse,
};
use crate::models::conversation::{
    ConversationListResponse, ConversationView, CreateConversationRequest, ReadRequest,
    ReadStateResponse, UpdateConversationRequest,
};
use crate::models::friend::FriendshipStatus as ReqStatus;
use crate::models::friend::{
    CreateFriendRequest, FriendListResponse, FriendStatusResponse, FriendshipListResponse,
    FriendshipStatus, FriendshipView,
};
use crate::models::group::{
    AddGroupMembersRequest, AddGroupMembersResponse, CreateGroupRequest,
    GroupAnnouncementAckResponse, GroupAnnouncementAcksResponse, GroupAnnouncementListResponse,
    GroupJoinRequestListResponse, GroupJoinRequestStatus, GroupJoinRequestView, GroupJoinResponse,
    GroupListResponse, GroupMemberListResponse, GroupMemberView, GroupSearchResponse, GroupView,
    JoinGroupRequest, MuteAllRequest, UpdateGroupMemberRequest, UpdateGroupRequest,
};
use crate::models::message::{
    ListMessagesQuery, MessageListResponse, MessageView, SendMessageRequest,
};
use crate::models::moment::{
    CreateCommentRequest, CreateMomentRequest, FeedQuery, ListQuery, MomentCommentListResponse,
    MomentCommentView, MomentLikeResponse, MomentListResponse, MomentView,
};
use crate::models::sync::{BootstrapResponse, SyncEventsQuery, SyncEventsResponse};
use crate::models::user::{
    DeviceSessionListResponse, DeviceView, MeView, UserListResponse, UserView,
};
use crate::models::virtual_contact::*;
use crate::routes::extractors::{ApiJson, ApiPath, ApiQuery};
use crate::services::auth::{
    self, ImTokenResponse, LoginRequest, LogoutRequest, RefreshRequest, RegisterRequest,
    TokenPairResponse,
};
use crate::services::email_code::{
    self, EmailCodeResponse, ForgotPasswordRequest, ResetPasswordRequest, SendEmailCodeRequest,
};
use crate::services::user::{self, ChangePasswordRequest, UpdateDeviceRequest, UpdateMeRequest};
use crate::services::{
    app_release, auth as auth_service, conversation, friend, group, media, message, moment, sync,
    virtual_contact, workspace,
};
use crate::state::AppState;

// ---------------------------------------------------------------------------
// Query DTOs
// ---------------------------------------------------------------------------
#[derive(Debug, Deserialize, Default)]
pub struct SearchUsersQuery {
    pub q: Option<String>,
    pub limit: Option<i64>,
    pub cursor: Option<String>,
}
#[derive(Debug, Deserialize, Default)]
pub struct FriendRequestsQuery {
    pub direction: Option<String>,
    pub status: Option<ReqStatus>,
    pub limit: Option<i64>,
    pub cursor: Option<String>,
}
#[derive(Debug, Deserialize, Default)]
pub struct FriendsQuery {
    pub q: Option<String>,
    pub limit: Option<i64>,
    pub cursor: Option<String>,
}
#[derive(Debug, Deserialize)]
pub struct FriendStatusQuery {
    pub user_id: Uuid,
}
#[derive(Debug, Deserialize, Default)]
pub struct PageQuery {
    pub limit: Option<i64>,
    pub cursor: Option<String>,
}
#[derive(Debug, Deserialize, Default)]
pub struct VcListQuery {
    pub include_deleted: Option<bool>,
    pub limit: Option<i64>,
    pub cursor: Option<String>,
}
#[derive(Debug, Deserialize, Default)]
pub struct RunsQuery {
    pub status: Option<VcRunStatus>,
    pub limit: Option<i64>,
    pub cursor: Option<String>,
}
#[derive(Debug, Deserialize, Default)]
pub struct RunEventsQuery {
    pub after_seq: Option<i64>,
    pub kinds: Option<String>,
    pub limit: Option<i64>,
}
#[derive(Debug, Deserialize, Default)]
pub struct DevicesQuery {
    pub include_revoked: Option<bool>,
}
#[derive(Debug, Deserialize, Default)]
pub struct GroupSearchQuery {
    pub q: Option<String>,
    pub limit: Option<i64>,
    pub cursor: Option<String>,
}
#[derive(Debug, Deserialize, Default)]
pub struct GroupJoinRequestsQuery {
    pub status: Option<String>,
    pub limit: Option<i64>,
    pub cursor: Option<String>,
}

fn page(limit: Option<i64>, cursor: Option<&str>, default: i64, max: i64) -> AppResult<(i64, i64)> {
    Ok((
        crate::validation::normalize_limit(limit, default, max)?,
        crate::cursor::decode_offset(cursor)?,
    ))
}

// ---------------------------------------------------------------------------
// Auth
// ---------------------------------------------------------------------------
pub async fn register(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    ApiJson(req): ApiJson<RegisterRequest>,
) -> AppResult<(StatusCode, Json<TokenPairResponse>)> {
    let client = auth_service::ClientContext::from_headers(&headers);
    Ok((
        StatusCode::CREATED,
        Json(auth::register(&state, req, &client).await?),
    ))
}
fn client_ip(headers: &HeaderMap) -> Option<String> {
    let raw = headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(',').next())
        .or_else(|| headers.get("x-real-ip").and_then(|v| v.to_str().ok()))?;
    raw.trim()
        .parse::<std::net::IpAddr>()
        .ok()
        .map(|ip| ip.to_string())
}

pub async fn send_email_code(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    ApiJson(req): ApiJson<SendEmailCodeRequest>,
) -> AppResult<(StatusCode, Json<EmailCodeResponse>)> {
    Ok((
        StatusCode::ACCEPTED,
        Json(email_code::send_email_code(&state, req, client_ip(&headers)).await?),
    ))
}

pub async fn forgot_password(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    ApiJson(req): ApiJson<ForgotPasswordRequest>,
) -> AppResult<(StatusCode, Json<EmailCodeResponse>)> {
    Ok((
        StatusCode::ACCEPTED,
        Json(email_code::forgot_password(&state, req, client_ip(&headers)).await?),
    ))
}

pub async fn reset_password(
    State(state): State<Arc<AppState>>,
    ApiJson(req): ApiJson<ResetPasswordRequest>,
) -> AppResult<StatusCode> {
    email_code::reset_password(&state, req).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn login(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    ApiJson(req): ApiJson<LoginRequest>,
) -> AppResult<Json<TokenPairResponse>> {
    let client = auth_service::ClientContext::from_headers(&headers);
    Ok(Json(auth::login(&state, req, &client).await?))
}
pub async fn refresh(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    ApiJson(req): ApiJson<RefreshRequest>,
) -> AppResult<Json<TokenPairResponse>> {
    let client = auth_service::ClientContext::from_headers(&headers);
    Ok(Json(auth::refresh(&state, req, &client).await?))
}
pub async fn logout(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    body: Bytes,
) -> AppResult<StatusCode> {
    let req = if body.is_empty() {
        LogoutRequest::default()
    } else {
        serde_json::from_slice::<LogoutRequest>(&body)
            .map_err(|e| AppError::bad_request(format!("invalid JSON body: {e}")))?
    };
    auth::logout(&state, &auth.user, &auth.device_id, req).await?;
    Ok(StatusCode::NO_CONTENT)
}
pub async fn im_token(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> AppResult<Json<ImTokenResponse>> {
    Ok(Json(
        auth_service::issue_im_token(&state, &auth.user, &auth.device_id).await?,
    ))
}

// ---------------------------------------------------------------------------
// Me & devices
// ---------------------------------------------------------------------------
pub async fn get_me(State(state): State<Arc<AppState>>, auth: AuthUser) -> AppResult<Json<MeView>> {
    Ok(Json(user::get_me(&state, &auth.user).await?))
}
pub async fn update_me(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiJson(req): ApiJson<UpdateMeRequest>,
) -> AppResult<Json<MeView>> {
    Ok(Json(user::update_me(&state, &auth.user, req).await?))
}
pub async fn change_password(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiJson(req): ApiJson<ChangePasswordRequest>,
) -> AppResult<StatusCode> {
    user::change_password(&state, &auth.user, &auth.device_id, req).await?;
    Ok(StatusCode::NO_CONTENT)
}
pub async fn update_device(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(device_id): ApiPath<String>,
    ApiJson(req): ApiJson<UpdateDeviceRequest>,
) -> AppResult<Json<DeviceView>> {
    Ok(Json(
        user::update_device(&state, &auth.user, &device_id, req).await?,
    ))
}
pub async fn delete_device(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(device_id): ApiPath<String>,
) -> AppResult<StatusCode> {
    user::delete_device(&state, &auth.user, &device_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
pub async fn list_devices(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiQuery(q): ApiQuery<DevicesQuery>,
) -> AppResult<Json<DeviceSessionListResponse>> {
    Ok(Json(
        user::list_device_sessions(
            &state,
            &auth.user,
            &auth.device_id,
            q.include_revoked.unwrap_or(false),
        )
        .await?,
    ))
}
pub async fn delete_account(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> AppResult<StatusCode> {
    user::delete_account(&state, &auth.user).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------------------------------------------------------------------------
// User-level BYOK AI config + smart suggestions
// ---------------------------------------------------------------------------
pub async fn get_ai_config(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> AppResult<Json<AiConfigView>> {
    Ok(Json(state.ai.get_config_view(auth.user.id).await?))
}
pub async fn put_ai_config(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiJson(req): ApiJson<PutAiConfigRequest>,
) -> AppResult<Json<AiConfigView>> {
    Ok(Json(state.ai.put_config(auth.user.id, req).await?))
}
pub async fn delete_ai_config(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> AppResult<StatusCode> {
    state.ai.delete_config(auth.user.id).await?;
    Ok(StatusCode::NO_CONTENT)
}
pub async fn test_ai_config(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> AppResult<Json<AiConfigTestResponse>> {
    Ok(Json(state.ai.test_config(auth.user.id).await?))
}
pub async fn ai_suggestions(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiJson(req): ApiJson<SuggestionsRequest>,
) -> AppResult<Json<SuggestionsResponse>> {
    Ok(Json(state.ai.suggestions(&auth.user, &req).await?))
}

// ---------------------------------------------------------------------------
// Users
// ---------------------------------------------------------------------------
pub async fn search_users(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiQuery(q): ApiQuery<SearchUsersQuery>,
) -> AppResult<Json<UserListResponse>> {
    let limit = crate::validation::normalize_limit(q.limit, 20, 50)?;
    let offset = crate::cursor::decode_offset(q.cursor.as_deref())?;
    Ok(Json(
        user::search_users(
            &state,
            &auth.user,
            q.q.as_deref().unwrap_or(""),
            limit,
            offset,
        )
        .await?,
    ))
}
pub async fn get_user_by_zak_id(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(zak_id): ApiPath<String>,
) -> AppResult<Json<UserView>> {
    Ok(Json(
        user::get_user_by_zak_id(&state, &auth.user, &zak_id).await?,
    ))
}
pub async fn get_user(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(user_id): ApiPath<Uuid>,
) -> AppResult<Json<UserView>> {
    Ok(Json(user::get_user(&state, &auth.user, user_id).await?))
}
pub async fn list_user_moments(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(user_id): ApiPath<Uuid>,
    ApiQuery(q): ApiQuery<FeedQuery>,
) -> AppResult<Json<MomentListResponse>> {
    Ok(Json(
        moment::user_moments(&state, &auth.user, user_id, q).await?,
    ))
}

// ---------------------------------------------------------------------------
// Friends
// ---------------------------------------------------------------------------
pub async fn create_friend_request(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiJson(req): ApiJson<CreateFriendRequest>,
) -> AppResult<(StatusCode, Json<FriendshipView>)> {
    let (view, auto) = friend::send_request(&state, &auth.user, req).await?;
    Ok((
        if auto {
            StatusCode::OK
        } else {
            StatusCode::CREATED
        },
        Json(view),
    ))
}
pub async fn list_friend_requests(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiQuery(q): ApiQuery<FriendRequestsQuery>,
) -> AppResult<Json<FriendshipListResponse>> {
    let limit = crate::validation::normalize_limit(q.limit, 20, 100)?;
    let offset = crate::cursor::decode_offset(q.cursor.as_deref())?;
    Ok(Json(
        friend::list_requests(
            &state,
            &auth.user,
            q.direction.as_deref(),
            q.status,
            limit,
            offset,
        )
        .await?,
    ))
}
pub async fn accept_friend_request(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(request_id): ApiPath<Uuid>,
) -> AppResult<Json<FriendshipView>> {
    Ok(Json(
        friend::accept_request(&state, &auth.user, request_id).await?,
    ))
}
pub async fn reject_friend_request(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(request_id): ApiPath<Uuid>,
) -> AppResult<Json<FriendshipView>> {
    Ok(Json(
        friend::reject_request(&state, &auth.user, request_id).await?,
    ))
}
pub async fn list_friends(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiQuery(q): ApiQuery<FriendsQuery>,
) -> AppResult<Json<FriendListResponse>> {
    let limit = crate::validation::normalize_limit(q.limit, 100, 500)?;
    let offset = crate::cursor::decode_offset(q.cursor.as_deref())?;
    Ok(Json(
        friend::list_friends(&state, &auth.user, q.q.as_deref(), limit, offset).await?,
    ))
}
pub async fn friend_status(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiQuery(q): ApiQuery<FriendStatusQuery>,
) -> AppResult<Json<FriendStatusResponse>> {
    Ok(Json(
        friend::friend_status(&state, &auth.user, q.user_id).await?,
    ))
}
pub async fn delete_friend(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(user_id): ApiPath<Uuid>,
) -> AppResult<StatusCode> {
    friend::delete_friend(&state, &auth.user, user_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------------------------------------------------------------------------
// Conversations & messages
// ---------------------------------------------------------------------------
pub async fn list_conversations(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiQuery(q): ApiQuery<PageQuery>,
) -> AppResult<Json<ConversationListResponse>> {
    let (limit, offset) = page(q.limit, q.cursor.as_deref(), 50, 100)?;
    Ok(Json(
        conversation::list_conversations(&state, &auth.user, limit, offset).await?,
    ))
}
pub async fn create_conversation(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiJson(req): ApiJson<CreateConversationRequest>,
) -> AppResult<(StatusCode, Json<ConversationView>)> {
    let (view, created) = conversation::start_direct(&state, &auth.user, req).await?;
    Ok((
        if created {
            StatusCode::CREATED
        } else {
            StatusCode::OK
        },
        Json(view),
    ))
}
pub async fn get_conversation(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(conversation_id): ApiPath<Uuid>,
) -> AppResult<Json<ConversationView>> {
    Ok(Json(
        conversation::get_conversation(&state, &auth.user, conversation_id).await?,
    ))
}
pub async fn update_conversation(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(conversation_id): ApiPath<Uuid>,
    ApiJson(req): ApiJson<UpdateConversationRequest>,
) -> AppResult<Json<ConversationView>> {
    Ok(Json(
        conversation::update_conversation(&state, &auth.user, conversation_id, req).await?,
    ))
}
pub async fn mark_read(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(conversation_id): ApiPath<Uuid>,
    ApiJson(req): ApiJson<ReadRequest>,
) -> AppResult<Json<ReadStateResponse>> {
    Ok(Json(
        conversation::mark_read(&state, &auth.user, conversation_id, req).await?,
    ))
}
pub async fn read_state(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(conversation_id): ApiPath<Uuid>,
) -> AppResult<Json<ReadStateResponse>> {
    Ok(Json(
        conversation::read_state(&state, &auth.user, conversation_id).await?,
    ))
}
pub async fn clear_history(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(conversation_id): ApiPath<Uuid>,
) -> AppResult<Json<ConversationView>> {
    Ok(Json(
        conversation::clear_history(&state, &auth.user, conversation_id).await?,
    ))
}
pub async fn list_messages(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(conversation_id): ApiPath<Uuid>,
    ApiQuery(q): ApiQuery<ListMessagesQuery>,
) -> AppResult<Json<MessageListResponse>> {
    Ok(Json(
        message::list_messages(&state, &auth.user, conversation_id, q).await?,
    ))
}
pub async fn send_message(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(conversation_id): ApiPath<Uuid>,
    ApiJson(req): ApiJson<SendMessageRequest>,
) -> AppResult<(StatusCode, Json<MessageView>)> {
    let (view, created) = message::send_message(&state, &auth.user, conversation_id, req).await?;
    Ok((
        if created {
            StatusCode::CREATED
        } else {
            StatusCode::OK
        },
        Json(view),
    ))
}
pub async fn get_message(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath((conversation_id, message_id)): ApiPath<(Uuid, Uuid)>,
) -> AppResult<Json<MessageView>> {
    Ok(Json(
        message::get_message(&state, &auth.user, conversation_id, message_id).await?,
    ))
}
pub async fn recall_message(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath((conversation_id, message_id)): ApiPath<(Uuid, Uuid)>,
) -> AppResult<Json<MessageView>> {
    Ok(Json(
        message::recall_message(&state, &auth.user, conversation_id, message_id).await?,
    ))
}
pub async fn delete_message(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath((conversation_id, message_id)): ApiPath<(Uuid, Uuid)>,
) -> AppResult<Json<MessageView>> {
    Ok(Json(
        message::delete_message(&state, &auth.user, conversation_id, message_id).await?,
    ))
}

// ---------------------------------------------------------------------------
// Sync
// ---------------------------------------------------------------------------
pub async fn sync_bootstrap(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> AppResult<Json<BootstrapResponse>> {
    Ok(Json(sync::bootstrap(&state, &auth.user).await?))
}
pub async fn sync_events(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiQuery(q): ApiQuery<SyncEventsQuery>,
) -> AppResult<Json<SyncEventsResponse>> {
    Ok(Json(sync::events(&state, &auth.user, q).await?))
}

// ---------------------------------------------------------------------------
// Groups
// ---------------------------------------------------------------------------
pub async fn create_group(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiJson(req): ApiJson<CreateGroupRequest>,
) -> AppResult<(StatusCode, Json<GroupView>)> {
    Ok((
        StatusCode::CREATED,
        Json(group::create_group(&state, &auth.user, req).await?),
    ))
}
pub async fn list_groups(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiQuery(q): ApiQuery<PageQuery>,
) -> AppResult<Json<GroupListResponse>> {
    let (limit, offset) = page(q.limit, q.cursor.as_deref(), 50, 200)?;
    Ok(Json(
        group::list_groups(&state, &auth.user, limit, offset).await?,
    ))
}
pub async fn get_group(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(group_id): ApiPath<Uuid>,
) -> AppResult<Json<GroupView>> {
    Ok(Json(group::get_group(&state, &auth.user, group_id).await?))
}
pub async fn update_group(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(group_id): ApiPath<Uuid>,
    ApiJson(req): ApiJson<UpdateGroupRequest>,
) -> AppResult<Json<GroupView>> {
    Ok(Json(
        group::update_group(&state, &auth.user, group_id, req).await?,
    ))
}
pub async fn dissolve_group(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(group_id): ApiPath<Uuid>,
) -> AppResult<StatusCode> {
    group::dissolve_group(&state, &auth.user, group_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
pub async fn list_group_members(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(group_id): ApiPath<Uuid>,
    ApiQuery(q): ApiQuery<PageQuery>,
) -> AppResult<Json<GroupMemberListResponse>> {
    let (limit, offset) = page(q.limit, q.cursor.as_deref(), 100, 500)?;
    Ok(Json(
        group::list_members(&state, &auth.user, group_id, limit, offset).await?,
    ))
}
pub async fn add_group_members(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(group_id): ApiPath<Uuid>,
    ApiJson(req): ApiJson<AddGroupMembersRequest>,
) -> AppResult<Json<AddGroupMembersResponse>> {
    Ok(Json(
        group::add_members(&state, &auth.user, group_id, req).await?,
    ))
}
pub async fn update_group_member(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath((group_id, user_id)): ApiPath<(Uuid, Uuid)>,
    ApiJson(req): ApiJson<UpdateGroupMemberRequest>,
) -> AppResult<Json<GroupMemberView>> {
    Ok(Json(
        group::update_group_member(&state, &auth.user, group_id, user_id, req).await?,
    ))
}
pub async fn remove_group_member(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath((group_id, user_id)): ApiPath<(Uuid, Uuid)>,
) -> AppResult<StatusCode> {
    group::remove_member(&state, &auth.user, group_id, user_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
pub async fn leave_group(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(group_id): ApiPath<Uuid>,
) -> AppResult<StatusCode> {
    group::leave_group(&state, &auth.user, group_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
pub async fn search_groups(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiQuery(q): ApiQuery<GroupSearchQuery>,
) -> AppResult<Json<GroupSearchResponse>> {
    let limit = crate::validation::normalize_limit(q.limit, 20, 50)?;
    let offset = crate::cursor::decode_offset(q.cursor.as_deref())?;
    Ok(Json(
        group::search_groups(
            &state,
            &auth.user,
            q.q.as_deref().unwrap_or(""),
            limit,
            offset,
        )
        .await?,
    ))
}
pub async fn join_group(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(group_id): ApiPath<Uuid>,
    body: Bytes,
) -> AppResult<(StatusCode, Json<GroupJoinResponse>)> {
    let req = if body.is_empty() {
        JoinGroupRequest::default()
    } else {
        serde_json::from_slice::<JoinGroupRequest>(&body)
            .map_err(|e| AppError::bad_request(format!("invalid JSON body: {e}")))?
    };
    let (response, created) = group::join_group(&state, &auth.user, group_id, req).await?;
    Ok((
        if created {
            StatusCode::CREATED
        } else {
            StatusCode::OK
        },
        Json(response),
    ))
}
pub async fn list_join_requests(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(group_id): ApiPath<Uuid>,
    ApiQuery(q): ApiQuery<GroupJoinRequestsQuery>,
) -> AppResult<Json<GroupJoinRequestListResponse>> {
    let (limit, offset) = page(q.limit, q.cursor.as_deref(), 20, 100)?;
    let status = match q.status.as_deref().map(str::trim) {
        None | Some("") | Some("pending") => Some(GroupJoinRequestStatus::Pending),
        Some("approved") => Some(GroupJoinRequestStatus::Approved),
        Some("rejected") => Some(GroupJoinRequestStatus::Rejected),
        Some("all") => None,
        Some(_) => {
            return Err(AppError::validation(
                "status",
                "status 必须是 pending/approved/rejected/all",
            ))
        }
    };
    Ok(Json(
        group::list_join_requests(&state, &auth.user, group_id, status, limit, offset).await?,
    ))
}
pub async fn approve_join_request(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath((group_id, request_id)): ApiPath<(Uuid, Uuid)>,
) -> AppResult<Json<GroupJoinRequestView>> {
    Ok(Json(
        group::approve_join_request(&state, &auth.user, group_id, request_id).await?,
    ))
}
pub async fn reject_join_request(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath((group_id, request_id)): ApiPath<(Uuid, Uuid)>,
) -> AppResult<Json<GroupJoinRequestView>> {
    Ok(Json(
        group::reject_join_request(&state, &auth.user, group_id, request_id).await?,
    ))
}
pub async fn set_mute_all(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(group_id): ApiPath<Uuid>,
    ApiJson(req): ApiJson<MuteAllRequest>,
) -> AppResult<Json<GroupView>> {
    Ok(Json(
        group::set_mute_all(&state, &auth.user, group_id, req).await?,
    ))
}
pub async fn list_announcements(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(group_id): ApiPath<Uuid>,
    ApiQuery(q): ApiQuery<PageQuery>,
) -> AppResult<Json<GroupAnnouncementListResponse>> {
    let (limit, offset) = page(q.limit, q.cursor.as_deref(), 20, 100)?;
    Ok(Json(
        group::list_announcements(&state, &auth.user, group_id, limit, offset).await?,
    ))
}
pub async fn ack_announcement(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath((group_id, announcement_id)): ApiPath<(Uuid, Uuid)>,
) -> AppResult<Json<GroupAnnouncementAckResponse>> {
    Ok(Json(
        group::ack_announcement(&state, &auth.user, group_id, announcement_id).await?,
    ))
}
pub async fn announcement_acks(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath((group_id, announcement_id)): ApiPath<(Uuid, Uuid)>,
    ApiQuery(q): ApiQuery<PageQuery>,
) -> AppResult<Json<GroupAnnouncementAcksResponse>> {
    let (limit, offset) = page(q.limit, q.cursor.as_deref(), 100, 500)?;
    Ok(Json(
        group::announcement_acks(&state, &auth.user, group_id, announcement_id, limit, offset)
            .await?,
    ))
}

// ---------------------------------------------------------------------------
// Moments
// ---------------------------------------------------------------------------
pub async fn create_moment(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiJson(req): ApiJson<CreateMomentRequest>,
) -> AppResult<(StatusCode, Json<MomentView>)> {
    Ok((
        StatusCode::CREATED,
        Json(moment::create_moment(&state, &auth.user, req).await?),
    ))
}
pub async fn moments_feed(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiQuery(q): ApiQuery<FeedQuery>,
) -> AppResult<Json<MomentListResponse>> {
    Ok(Json(moment::feed(&state, &auth.user, q).await?))
}
pub async fn get_moment(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(moment_id): ApiPath<Uuid>,
) -> AppResult<Json<MomentView>> {
    Ok(Json(moment::detail(&state, &auth.user, moment_id).await?))
}
pub async fn delete_moment(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(moment_id): ApiPath<Uuid>,
) -> AppResult<StatusCode> {
    moment::delete_moment(&state, &auth.user, moment_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
pub async fn like_moment(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(moment_id): ApiPath<Uuid>,
) -> AppResult<Json<MomentLikeResponse>> {
    Ok(Json(moment::like(&state, &auth.user, moment_id).await?))
}
pub async fn unlike_moment(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(moment_id): ApiPath<Uuid>,
) -> AppResult<Json<MomentLikeResponse>> {
    Ok(Json(moment::unlike(&state, &auth.user, moment_id).await?))
}
pub async fn list_moment_likes(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(moment_id): ApiPath<Uuid>,
    ApiQuery(q): ApiQuery<ListQuery>,
) -> AppResult<Json<UserListResponse>> {
    Ok(Json(
        moment::list_likes(&state, &auth.user, moment_id, q).await?,
    ))
}
pub async fn create_moment_comment(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(moment_id): ApiPath<Uuid>,
    ApiJson(req): ApiJson<CreateCommentRequest>,
) -> AppResult<(StatusCode, Json<MomentCommentView>)> {
    Ok((
        StatusCode::CREATED,
        Json(moment::create_comment(&state, &auth.user, moment_id, req).await?),
    ))
}
pub async fn list_moment_comments(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(moment_id): ApiPath<Uuid>,
    ApiQuery(q): ApiQuery<ListQuery>,
) -> AppResult<Json<MomentCommentListResponse>> {
    Ok(Json(
        moment::list_comments(&state, &auth.user, moment_id, q).await?,
    ))
}
pub async fn delete_moment_comment(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath((moment_id, comment_id)): ApiPath<(Uuid, Uuid)>,
) -> AppResult<StatusCode> {
    moment::delete_comment(&state, &auth.user, moment_id, comment_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------------------------------------------------------------------------
// Media
// ---------------------------------------------------------------------------
#[derive(Debug, Deserialize, Default)]
pub struct MediaContentQuery {
    pub token: Option<String>,
}

fn content_disposition(attachment: &crate::models::attachment::Attachment) -> String {
    let inline = attachment.mime_type.starts_with("image/")
        || attachment.mime_type.starts_with("video/")
        || attachment.mime_type.starts_with("audio/");
    let kind = if inline { "inline" } else { "attachment" };
    let fallback: String = attachment
        .original_filename
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let encoded = percent_encoding::utf8_percent_encode(
        &attachment.original_filename,
        percent_encoding::NON_ALPHANUMERIC,
    );
    format!("{kind}; filename=\"{fallback}\"; filename*=UTF-8''{encoded}")
}

fn client_ip_from_headers(headers: &HeaderMap) -> &str {
    if let Some(ip) = headers
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return ip;
    }
    headers
        .get("x-real-ip")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("unknown")
}

/// Streams attachment bytes from the internal object store through a stable
/// `/api/v1/media/{attachment_id}/content?token=...` URL (or Bearer auth).
pub async fn get_attachment_content(
    State(state): State<Arc<AppState>>,
    ApiPath(attachment_id): ApiPath<Uuid>,
    ApiQuery(q): ApiQuery<MediaContentQuery>,
    headers: HeaderMap,
) -> AppResult<Response> {
    let caller = match crate::auth::extractor::bearer_token(&headers) {
        Some(token) => crate::auth::extractor::authenticate_token(&state, &token)
            .await
            .ok()
            .map(|auth| auth.user),
        None => None,
    };
    let if_none_match = headers
        .get(IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok());
    let client_ip = client_ip_from_headers(&headers);
    let content = media::get_content(
        &state,
        caller.as_ref(),
        attachment_id,
        q.token.as_deref(),
        if_none_match,
        client_ip,
    )
    .await?;
    let cache_control =
        if content.attachment.purpose == crate::models::attachment::AttachmentPurpose::Avatar {
            // Public, immutable avatar bytes (content-addressed by attachment id).
            "public, max-age=604800, immutable"
        } else {
            "private, max-age=604800, immutable"
        };
    let mut builder = Response::builder()
        .header(CACHE_CONTROL, cache_control)
        .header(ETAG, content.etag.clone())
        .header("x-content-type-options", "nosniff");
    if content.not_modified {
        builder = builder.status(StatusCode::NOT_MODIFIED);
        return builder
            .body(Body::empty())
            .map_err(|err| AppError::internal(anyhow::anyhow!("build media response: {err}")));
    }
    let body = content
        .body
        .ok_or_else(|| AppError::internal(anyhow::anyhow!("media body missing")))?;
    let attachment = &content.attachment;
    let length = body
        .content_length
        .unwrap_or_else(|| attachment.size_bytes.max(0) as u64);
    builder = builder
        .status(StatusCode::OK)
        .header(CONTENT_TYPE, attachment.mime_type.clone())
        .header(CONTENT_LENGTH, length.to_string())
        .header(CONTENT_DISPOSITION, content_disposition(attachment));
    builder
        .body(Body::from_stream(body.stream))
        .map_err(|err| AppError::internal(anyhow::anyhow!("build media response: {err}")))
}

pub async fn latest_app_release(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> AppResult<Response> {
    let view = app_release::latest_view(&state)?;
    let etag = format!("\"{}\"", view.sha256);
    let cache = app_release::RELEASE_CACHE_CONTROL;
    if let Some(inm) = headers
        .get(IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
    {
        let matches = inm.split(',').any(|candidate| {
            let value = candidate.trim().trim_start_matches("W/").trim();
            value == "*" || value == etag
        });
        if matches {
            return Response::builder()
                .status(StatusCode::NOT_MODIFIED)
                .header(CACHE_CONTROL, cache)
                .header(ETAG, etag)
                .body(Body::empty())
                .map_err(|err| {
                    AppError::internal(anyhow::anyhow!("build app release response: {err}"))
                });
        }
    }
    let body = serde_json::to_vec(&view)
        .map_err(|err| AppError::internal(anyhow::anyhow!("serialize app release: {err}")))?;
    Response::builder()
        .status(StatusCode::OK)
        .header(CONTENT_TYPE, "application/json")
        .header(CACHE_CONTROL, cache)
        .header(ETAG, etag)
        .body(Body::from(body))
        .map_err(|err| AppError::internal(anyhow::anyhow!("build app release response: {err}")))
}

pub async fn create_upload(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiJson(req): ApiJson<CreateUploadRequest>,
) -> AppResult<(StatusCode, Json<CreateUploadResponse>)> {
    Ok((
        StatusCode::CREATED,
        Json(media::create_upload(&state, &auth.user, req).await?),
    ))
}
pub async fn complete_upload(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(attachment_id): ApiPath<Uuid>,
    body: Bytes,
) -> AppResult<Json<AttachmentView>> {
    let req = if body.is_empty() {
        CompleteUploadRequest::default()
    } else {
        serde_json::from_slice::<CompleteUploadRequest>(&body)
            .map_err(|e| AppError::bad_request(format!("invalid JSON body: {e}")))?
    };
    Ok(Json(
        media::complete_upload(&state, &auth.user, attachment_id, req).await?,
    ))
}
pub async fn get_attachment(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(attachment_id): ApiPath<Uuid>,
) -> AppResult<Json<AttachmentView>> {
    Ok(Json(
        media::get_attachment(&state, &auth.user, attachment_id).await?,
    ))
}
pub async fn delete_attachment(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(attachment_id): ApiPath<Uuid>,
) -> AppResult<StatusCode> {
    media::delete_attachment(&state, &auth.user, attachment_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------------------------------------------------------------------------
// Virtual contacts
// ---------------------------------------------------------------------------
pub async fn create_virtual_contact(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiJson(req): ApiJson<CreateVirtualContactRequest>,
) -> AppResult<(StatusCode, Json<VirtualContactView>)> {
    Ok((
        StatusCode::CREATED,
        Json(virtual_contact::create_virtual_contact(&state, &auth.user, req).await?),
    ))
}
pub async fn list_my_virtual_contacts(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiQuery(q): ApiQuery<VcListQuery>,
) -> AppResult<Json<VirtualContactListResponse>> {
    let (limit, offset) = page(q.limit, q.cursor.as_deref(), 50, 100)?;
    Ok(Json(
        virtual_contact::list_mine(
            &state,
            &auth.user,
            q.include_deleted.unwrap_or(false),
            limit,
            offset,
        )
        .await?,
    ))
}
pub async fn get_virtual_contact(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
) -> AppResult<Json<VirtualContactView>> {
    Ok(Json(
        virtual_contact::get_virtual_contact(&state, &auth.user, contact_id).await?,
    ))
}
pub async fn update_virtual_contact(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
    ApiJson(req): ApiJson<UpdateVirtualContactRequest>,
) -> AppResult<Json<VirtualContactView>> {
    Ok(Json(
        virtual_contact::update_virtual_contact(&state, &auth.user, contact_id, req).await?,
    ))
}
pub async fn delete_virtual_contact(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
) -> AppResult<StatusCode> {
    virtual_contact::delete_virtual_contact(&state, &auth.user, contact_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
pub async fn get_vc_policies(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
) -> AppResult<Json<PoliciesResponse>> {
    Ok(Json(
        virtual_contact::get_policies(&state, &auth.user, contact_id).await?,
    ))
}
pub async fn put_vc_default_policy(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
    ApiJson(values): ApiJson<PolicyValues>,
) -> AppResult<Json<PoliciesResponse>> {
    Ok(Json(
        virtual_contact::put_default_policy(&state, &auth.user, contact_id, values).await?,
    ))
}
pub async fn put_vc_friend_policy(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath((contact_id, friend_user_id)): ApiPath<(Uuid, Uuid)>,
    ApiJson(values): ApiJson<FriendPolicyValues>,
) -> AppResult<Json<PoliciesResponse>> {
    Ok(Json(
        virtual_contact::put_friend_policy(&state, &auth.user, contact_id, friend_user_id, values)
            .await?,
    ))
}
pub async fn delete_vc_friend_policy(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath((contact_id, friend_user_id)): ApiPath<(Uuid, Uuid)>,
) -> AppResult<Json<PoliciesResponse>> {
    Ok(Json(
        virtual_contact::delete_friend_policy(&state, &auth.user, contact_id, friend_user_id)
            .await?,
    ))
}
pub async fn impersonate(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
    ApiJson(req): ApiJson<ImpersonateRequest>,
) -> AppResult<(StatusCode, Json<MessageView>)> {
    let (view, created) = virtual_contact::impersonate(&state, &auth.user, contact_id, req).await?;
    Ok((
        if created {
            StatusCode::CREATED
        } else {
            StatusCode::OK
        },
        Json(view),
    ))
}
// Owner-side friend request approval + virtual contact POV (owner only)
pub async fn list_vc_friend_requests(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
    ApiQuery(q): ApiQuery<FriendRequestsQuery>,
) -> AppResult<Json<FriendshipListResponse>> {
    let limit = crate::validation::normalize_limit(q.limit, 20, 100)?;
    let offset = crate::cursor::decode_offset(q.cursor.as_deref())?;
    Ok(Json(
        virtual_contact::list_contact_friend_requests(
            &state,
            &auth.user,
            contact_id,
            q.direction.as_deref(),
            q.status,
            limit,
            offset,
        )
        .await?,
    ))
}
pub async fn accept_vc_friend_request(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath((contact_id, request_id)): ApiPath<(Uuid, Uuid)>,
) -> AppResult<Json<FriendshipView>> {
    Ok(Json(
        virtual_contact::accept_contact_friend_request(&state, &auth.user, contact_id, request_id)
            .await?,
    ))
}
pub async fn reject_vc_friend_request(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath((contact_id, request_id)): ApiPath<(Uuid, Uuid)>,
) -> AppResult<Json<FriendshipView>> {
    Ok(Json(
        virtual_contact::reject_contact_friend_request(&state, &auth.user, contact_id, request_id)
            .await?,
    ))
}
pub async fn vc_pov_friends(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
    ApiQuery(q): ApiQuery<FriendsQuery>,
) -> AppResult<Json<FriendListResponse>> {
    let limit = crate::validation::normalize_limit(q.limit, 100, 500)?;
    let offset = crate::cursor::decode_offset(q.cursor.as_deref())?;
    Ok(Json(
        virtual_contact::pov_friends(
            &state,
            &auth.user,
            contact_id,
            q.q.as_deref(),
            limit,
            offset,
        )
        .await?,
    ))
}
pub async fn vc_pov_friend_requests(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
    ApiQuery(q): ApiQuery<FriendRequestsQuery>,
) -> AppResult<Json<FriendshipListResponse>> {
    let limit = crate::validation::normalize_limit(q.limit, 20, 100)?;
    let offset = crate::cursor::decode_offset(q.cursor.as_deref())?;
    Ok(Json(
        virtual_contact::pov_friend_requests(
            &state,
            &auth.user,
            contact_id,
            q.direction.as_deref(),
            q.status,
            limit,
            offset,
        )
        .await?,
    ))
}
pub async fn vc_pov_send_friend_request(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
    ApiJson(req): ApiJson<CreateFriendRequest>,
) -> AppResult<(StatusCode, Json<FriendshipView>)> {
    let (view, auto) =
        virtual_contact::pov_send_friend_request(&state, &auth.user, contact_id, req).await?;
    Ok((
        if auto {
            StatusCode::OK
        } else {
            StatusCode::CREATED
        },
        Json(view),
    ))
}
pub async fn vc_pov_conversations(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
    ApiQuery(q): ApiQuery<PageQuery>,
) -> AppResult<Json<ConversationListResponse>> {
    let (limit, offset) = page(q.limit, q.cursor.as_deref(), 50, 100)?;
    Ok(Json(
        virtual_contact::pov_conversations(&state, &auth.user, contact_id, limit, offset).await?,
    ))
}
pub async fn vc_pov_start_conversation(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
    ApiJson(req): ApiJson<PovStartConversationRequest>,
) -> AppResult<(StatusCode, Json<ConversationView>)> {
    let (view, created) =
        virtual_contact::pov_start_conversation(&state, &auth.user, contact_id, req).await?;
    Ok((
        if created {
            StatusCode::CREATED
        } else {
            StatusCode::OK
        },
        Json(view),
    ))
}
pub async fn list_vc_memories(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
    ApiQuery(q): ApiQuery<MemoryListQuery>,
) -> AppResult<Json<MemoryListResponse>> {
    Ok(Json(
        virtual_contact::list_memories(&state, &auth.user, contact_id, q).await?,
    ))
}
pub async fn create_vc_memory(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
    ApiJson(req): ApiJson<CreateMemoryRequest>,
) -> AppResult<(StatusCode, Json<MemoryView>)> {
    Ok((
        StatusCode::CREATED,
        Json(virtual_contact::add_memory(&state, &auth.user, contact_id, req).await?),
    ))
}
pub async fn delete_vc_memory(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath((contact_id, memory_id)): ApiPath<(Uuid, Uuid)>,
) -> AppResult<StatusCode> {
    virtual_contact::delete_memory(&state, &auth.user, contact_id, memory_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
pub async fn clear_vc_memories(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
    ApiQuery(q): ApiQuery<ClearMemoriesQuery>,
) -> AppResult<Json<ClearMemoriesResponse>> {
    Ok(Json(
        virtual_contact::clear_memories(&state, &auth.user, contact_id, q.source).await?,
    ))
}
#[derive(Debug, Deserialize, Default)]
pub struct ClearMemoriesQuery {
    pub source: Option<MemorySource>,
}
pub async fn create_distillation(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
    ApiJson(req): ApiJson<CreateDistillationRequest>,
) -> AppResult<(StatusCode, Json<DistillationView>)> {
    Ok((
        StatusCode::ACCEPTED,
        Json(virtual_contact::create_distillation(&state, &auth.user, contact_id, req).await?),
    ))
}
pub async fn list_distillations(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
    ApiQuery(q): ApiQuery<PageQuery>,
) -> AppResult<Json<DistillationListResponse>> {
    Ok(Json(
        virtual_contact::list_distillations(
            &state,
            &auth.user,
            contact_id,
            q.limit,
            q.cursor.as_deref(),
        )
        .await?,
    ))
}
pub async fn get_distillation(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath((contact_id, distillation_id)): ApiPath<(Uuid, Uuid)>,
) -> AppResult<Json<DistillationView>> {
    Ok(Json(
        virtual_contact::get_distillation(&state, &auth.user, contact_id, distillation_id).await?,
    ))
}
pub async fn apply_distillation(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath((contact_id, distillation_id)): ApiPath<(Uuid, Uuid)>,
    ApiJson(req): ApiJson<ApplyDistillationRequest>,
) -> AppResult<Json<VirtualContactView>> {
    Ok(Json(
        virtual_contact::apply_distillation(&state, &auth.user, contact_id, distillation_id, req)
            .await?,
    ))
}
pub async fn list_runs(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
    ApiQuery(q): ApiQuery<RunsQuery>,
) -> AppResult<Json<VcRunListResponse>> {
    Ok(Json(
        virtual_contact::list_runs(
            &state,
            &auth.user,
            contact_id,
            q.status,
            q.limit,
            q.cursor.as_deref(),
        )
        .await?,
    ))
}
pub async fn get_run(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath((contact_id, run_id)): ApiPath<(Uuid, Uuid)>,
) -> AppResult<Json<VcRunView>> {
    Ok(Json(
        virtual_contact::get_run(&state, &auth.user, contact_id, run_id).await?,
    ))
}
pub async fn list_run_events(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath((contact_id, run_id)): ApiPath<(Uuid, Uuid)>,
    ApiQuery(q): ApiQuery<RunEventsQuery>,
) -> AppResult<Json<VcRunEventListResponse>> {
    Ok(Json(
        virtual_contact::list_run_events(
            &state,
            &auth.user,
            contact_id,
            run_id,
            q.after_seq,
            q.kinds.as_deref(),
            q.limit,
        )
        .await?,
    ))
}
pub async fn sandbox_status(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
) -> AppResult<Json<SandboxStatusView>> {
    Ok(Json(
        virtual_contact::sandbox_status(&state, &auth.user, contact_id).await?,
    ))
}
pub async fn sandbox_start(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
) -> AppResult<Json<SandboxStatusView>> {
    Ok(Json(
        virtual_contact::sandbox_start(&state, &auth.user, contact_id).await?,
    ))
}
pub async fn sandbox_stop(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
) -> AppResult<Json<SandboxStatusView>> {
    Ok(Json(
        virtual_contact::sandbox_stop(&state, &auth.user, contact_id).await?,
    ))
}
pub async fn sandbox_restart(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
) -> AppResult<Json<SandboxStatusView>> {
    Ok(Json(
        virtual_contact::sandbox_restart(&state, &auth.user, contact_id).await?,
    ))
}
pub async fn sandbox_logs(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
    ApiQuery(q): ApiQuery<SandboxLogsQuery>,
) -> AppResult<Json<SandboxLogListResponse>> {
    Ok(Json(
        virtual_contact::list_sandbox_logs(&state, &auth.user, contact_id, q).await?,
    ))
}
pub async fn sandbox_exec(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
    ApiJson(req): ApiJson<SandboxExecRequest>,
) -> AppResult<Json<serde_json::Value>> {
    Ok(Json(
        virtual_contact::sandbox_exec(&state, &auth.user, contact_id, req).await?,
    ))
}

#[derive(Debug, Deserialize, Default)]
pub struct WorkspaceListQuery {
    pub path: Option<String>,
    pub recursive: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct WorkspaceFileQuery {
    pub path: String,
}

#[derive(Debug, Deserialize)]
pub struct WorkspaceDeleteQuery {
    pub path: String,
    pub permanent: Option<bool>,
}

pub async fn workspace_list(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
    ApiQuery(q): ApiQuery<WorkspaceListQuery>,
) -> AppResult<Json<serde_json::Value>> {
    Ok(Json(
        workspace::panel_list(
            &state,
            &auth.user,
            contact_id,
            q.path.as_deref().unwrap_or(""),
            q.recursive.unwrap_or(false),
        )
        .await?,
    ))
}

pub async fn workspace_download(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
    ApiQuery(q): ApiQuery<WorkspaceFileQuery>,
) -> AppResult<Response> {
    let file = workspace::panel_download(&state, &auth.user, contact_id, &q.path).await?;
    let filename = file
        .path
        .rsplit('/')
        .next()
        .unwrap_or("workspace-file")
        .chars()
        .map(|c| {
            if c == '"' || c == '\\' || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect::<String>();
    let disposition = format!(
        "attachment; filename*=UTF-8''{}",
        url::form_urlencoded::byte_serialize(filename.as_bytes()).collect::<String>()
    );
    Response::builder()
        .status(StatusCode::OK)
        .header(CONTENT_TYPE, "application/octet-stream")
        .header(CONTENT_DISPOSITION, disposition)
        .header(CONTENT_LENGTH, file.bytes.len())
        .body(Body::from(file.bytes))
        .map_err(|e| AppError::internal(anyhow::anyhow!("build download response: {e}")))
}

pub async fn workspace_delete(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    ApiPath(contact_id): ApiPath<Uuid>,
    ApiQuery(q): ApiQuery<WorkspaceDeleteQuery>,
) -> AppResult<Json<serde_json::Value>> {
    Ok(Json(
        workspace::panel_delete(
            &state,
            &auth.user,
            contact_id,
            &q.path,
            q.permanent.unwrap_or(false),
        )
        .await?,
    ))
}

#[allow(dead_code)]
fn _unused(_: FriendshipStatus, _: Utc) {}
