//! Router assembly, request-id/metrics middleware, health and metrics endpoints.

pub mod extractors;
pub mod handlers;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post, put};
use axum::{Json, Router};
use serde_json::json;
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;
use uuid::Uuid;

use crate::error::{with_request_id, AppError, AppResult};
use crate::state::AppState;

static HTTP_REQUESTS_TOTAL: AtomicU64 = AtomicU64::new(0);

async fn request_id_middleware(req: Request, next: Next) -> Response {
    let incoming = req
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| v.to_string());
    let id =
        incoming.unwrap_or_else(|| format!("req_{}", &Uuid::new_v4().simple().to_string()[..16]));
    let header_id = id.clone();
    let mut response = with_request_id(id, next.run(req)).await;
    if let Ok(value) = HeaderValue::from_str(&header_id) {
        response.headers_mut().insert("x-request-id", value);
    }
    response
}

async fn metrics_middleware(req: Request, next: Next) -> Response {
    HTTP_REQUESTS_TOTAL.fetch_add(1, Ordering::Relaxed);
    next.run(req).await
}

pub fn build_router(state: Arc<AppState>) -> Router {
    let api = Router::new()
        // Auth
        .route("/auth/register", post(handlers::register))
        .route("/auth/email-code", post(handlers::send_email_code))
        .route("/auth/password/forgot", post(handlers::forgot_password))
        .route("/auth/password/reset", post(handlers::reset_password))
        .route("/auth/login", post(handlers::login))
        .route("/auth/refresh", post(handlers::refresh))
        .route("/auth/logout", post(handlers::logout))
        .route("/auth/im-token", post(handlers::im_token))
        // Me & devices
        .route("/me", get(handlers::get_me).patch(handlers::update_me))
        .route("/me/password", put(handlers::change_password))
        .route(
            "/me/ai-config",
            get(handlers::get_ai_config)
                .put(handlers::put_ai_config)
                .delete(handlers::delete_ai_config),
        )
        .route("/me/ai-config/test", post(handlers::test_ai_config))
        .route("/ai/suggestions", post(handlers::ai_suggestions))
        .route("/me/devices", get(handlers::list_devices))
        .route("/me/account", delete(handlers::delete_account))
        .route(
            "/me/devices/{device_id}",
            put(handlers::update_device).delete(handlers::delete_device),
        )
        // Users
        .route("/users/search", get(handlers::search_users))
        .route(
            "/users/by-zak-id/{zak_id}",
            get(handlers::get_user_by_zak_id),
        )
        // Deprecated input-compat alias (output/docs use ZakID only).
        .route(
            "/users/by-rain-id/{zak_id}",
            get(handlers::get_user_by_zak_id),
        )
        .route("/users/{user_id}", get(handlers::get_user))
        .route("/users/{user_id}/moments", get(handlers::list_user_moments))
        // Friends
        .route(
            "/friends/requests",
            post(handlers::create_friend_request).get(handlers::list_friend_requests),
        )
        .route(
            "/friends/requests/{request_id}/accept",
            post(handlers::accept_friend_request),
        )
        .route(
            "/friends/requests/{request_id}/reject",
            post(handlers::reject_friend_request),
        )
        .route("/friends", get(handlers::list_friends))
        .route("/friends/status", get(handlers::friend_status))
        .route("/friends/{user_id}", delete(handlers::delete_friend))
        // Conversations
        .route(
            "/conversations",
            get(handlers::list_conversations).post(handlers::create_conversation),
        )
        .route(
            "/conversations/{conversation_id}",
            get(handlers::get_conversation).patch(handlers::update_conversation),
        )
        .route(
            "/conversations/{conversation_id}/read",
            post(handlers::mark_read),
        )
        .route(
            "/conversations/{conversation_id}/read-state",
            get(handlers::read_state),
        )
        .route(
            "/conversations/{conversation_id}/clear",
            post(handlers::clear_history),
        )
        // Messages
        .route(
            "/conversations/{conversation_id}/messages",
            get(handlers::list_messages).post(handlers::send_message),
        )
        .route(
            "/conversations/{conversation_id}/messages/{message_id}",
            get(handlers::get_message).delete(handlers::recall_message),
        )
        .route(
            "/conversations/{conversation_id}/messages/{message_id}/delete",
            post(handlers::delete_message),
        )
        // Sync
        .route("/sync/bootstrap", get(handlers::sync_bootstrap))
        .route("/sync/events", get(handlers::sync_events))
        // Groups
        .route(
            "/groups",
            post(handlers::create_group).get(handlers::list_groups),
        )
        .route("/groups/search", get(handlers::search_groups))
        .route(
            "/groups/{group_id}",
            get(handlers::get_group)
                .patch(handlers::update_group)
                .delete(handlers::dissolve_group),
        )
        .route("/groups/{group_id}/mute-all", post(handlers::set_mute_all))
        .route(
            "/groups/{group_id}/members",
            get(handlers::list_group_members).post(handlers::add_group_members),
        )
        .route(
            "/groups/{group_id}/members/{user_id}",
            patch(handlers::update_group_member).delete(handlers::remove_group_member),
        )
        .route("/groups/{group_id}/leave", post(handlers::leave_group))
        .route("/groups/{group_id}/join", post(handlers::join_group))
        .route(
            "/groups/{group_id}/join-requests",
            get(handlers::list_join_requests),
        )
        .route(
            "/groups/{group_id}/join-requests/{request_id}/approve",
            post(handlers::approve_join_request),
        )
        .route(
            "/groups/{group_id}/join-requests/{request_id}/reject",
            post(handlers::reject_join_request),
        )
        .route(
            "/groups/{group_id}/announcements",
            get(handlers::list_announcements),
        )
        .route(
            "/groups/{group_id}/announcements/{announcement_id}/ack",
            post(handlers::ack_announcement),
        )
        .route(
            "/groups/{group_id}/announcements/{announcement_id}/acks",
            get(handlers::announcement_acks),
        )
        // Moments
        .route("/moments", post(handlers::create_moment))
        .route("/moments/feed", get(handlers::moments_feed))
        .route(
            "/moments/{moment_id}",
            get(handlers::get_moment).delete(handlers::delete_moment),
        )
        .route(
            "/moments/{moment_id}/like",
            put(handlers::like_moment).delete(handlers::unlike_moment),
        )
        .route(
            "/moments/{moment_id}/likes",
            get(handlers::list_moment_likes),
        )
        .route(
            "/moments/{moment_id}/comments",
            post(handlers::create_moment_comment).get(handlers::list_moment_comments),
        )
        .route(
            "/moments/{moment_id}/comments/{comment_id}",
            delete(handlers::delete_moment_comment),
        )
        // Media
        .route("/media/uploads", post(handlers::create_upload))
        .route(
            "/media/uploads/{attachment_id}/complete",
            post(handlers::complete_upload),
        )
        .route(
            "/media/{attachment_id}",
            get(handlers::get_attachment).delete(handlers::delete_attachment),
        )
        .route(
            "/media/{attachment_id}/content",
            get(handlers::get_attachment_content),
        )
        // In-app update metadata (anonymous; served by Nginx /downloads/zakchat/latest.apk)
        .route("/app/latest", get(handlers::latest_app_release))
        // Virtual contacts (control plane: owner only)
        .route("/virtual-contacts", post(handlers::create_virtual_contact))
        .route(
            "/virtual-contacts/mine",
            get(handlers::list_my_virtual_contacts),
        )
        .route(
            "/virtual-contacts/{contact_id}",
            get(handlers::get_virtual_contact)
                .patch(handlers::update_virtual_contact)
                .delete(handlers::delete_virtual_contact),
        )
        .route(
            "/virtual-contacts/{contact_id}/policies",
            get(handlers::get_vc_policies),
        )
        .route(
            "/virtual-contacts/{contact_id}/policies/default",
            put(handlers::put_vc_default_policy),
        )
        .route(
            "/virtual-contacts/{contact_id}/policies/friends/{friend_user_id}",
            put(handlers::put_vc_friend_policy).delete(handlers::delete_vc_friend_policy),
        )
        .route(
            "/virtual-contacts/{contact_id}/friend-requests",
            get(handlers::list_vc_friend_requests).post(handlers::vc_pov_send_friend_request),
        )
        .route(
            "/virtual-contacts/{contact_id}/friend-requests/{request_id}/accept",
            post(handlers::accept_vc_friend_request),
        )
        .route(
            "/virtual-contacts/{contact_id}/friend-requests/{request_id}/reject",
            post(handlers::reject_vc_friend_request),
        )
        // POV (virtual-contact perspective, owner only)
        .route(
            "/virtual-contacts/{contact_id}/friends",
            get(handlers::vc_pov_friends),
        )
        .route(
            "/virtual-contacts/{contact_id}/pov/friends",
            get(handlers::vc_pov_friends),
        )
        .route(
            "/virtual-contacts/{contact_id}/pov/conversations",
            get(handlers::vc_pov_conversations).post(handlers::vc_pov_start_conversation),
        )
        .route(
            "/virtual-contacts/{contact_id}/pov/friends/requests",
            get(handlers::vc_pov_friend_requests).post(handlers::vc_pov_send_friend_request),
        )
        .route(
            "/virtual-contacts/{contact_id}/impersonate",
            post(handlers::impersonate),
        )
        .route(
            "/virtual-contacts/{contact_id}/memories",
            get(handlers::list_vc_memories)
                .post(handlers::create_vc_memory)
                .delete(handlers::clear_vc_memories),
        )
        .route(
            "/virtual-contacts/{contact_id}/memories/{memory_id}",
            delete(handlers::delete_vc_memory),
        )
        .route(
            "/virtual-contacts/{contact_id}/persona/distillations",
            post(handlers::create_distillation).get(handlers::list_distillations),
        )
        .route(
            "/virtual-contacts/{contact_id}/persona/distillations/{distillation_id}",
            get(handlers::get_distillation),
        )
        .route(
            "/virtual-contacts/{contact_id}/persona/distillations/{distillation_id}/apply",
            post(handlers::apply_distillation),
        )
        .route(
            "/virtual-contacts/{contact_id}/runs",
            get(handlers::list_runs),
        )
        .route(
            "/virtual-contacts/{contact_id}/runs/{run_id}",
            get(handlers::get_run),
        )
        .route(
            "/virtual-contacts/{contact_id}/runs/{run_id}/events",
            get(handlers::list_run_events),
        )
        .route(
            "/virtual-contacts/{contact_id}/sandbox",
            get(handlers::sandbox_status),
        )
        .route(
            "/virtual-contacts/{contact_id}/sandbox/start",
            post(handlers::sandbox_start),
        )
        .route(
            "/virtual-contacts/{contact_id}/sandbox/stop",
            post(handlers::sandbox_stop),
        )
        .route(
            "/virtual-contacts/{contact_id}/sandbox/restart",
            post(handlers::sandbox_restart),
        )
        .route(
            "/virtual-contacts/{contact_id}/sandbox/logs",
            get(handlers::sandbox_logs),
        )
        .route(
            "/virtual-contacts/{contact_id}/sandbox/exec",
            post(handlers::sandbox_exec),
        )
        .route(
            "/virtual-contacts/{contact_id}/workspace",
            get(handlers::workspace_list).delete(handlers::workspace_delete),
        )
        .route(
            "/virtual-contacts/{contact_id}/workspace/file",
            get(handlers::workspace_download),
        )
        // Dev WebSocket channel (not part of OpenAPI; retained for local dev & tests)
        .route("/realtime/ws", get(crate::realtime::ws_handler))
        .with_state(state.clone());

    Router::new()
        .route("/healthz", get(healthz))
        .route("/readyz", get(readyz))
        .route("/metrics", get(metrics))
        .nest("/api/v1", api)
        .fallback(not_found_handler)
        .method_not_allowed_fallback(method_not_allowed_handler)
        .layer(middleware::from_fn(metrics_middleware))
        .layer(middleware::from_fn(request_id_middleware))
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods(Any)
                .allow_headers(Any),
        )
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn healthz() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok" }))
}

async fn readyz(State(state): State<Arc<AppState>>) -> AppResult<Json<serde_json::Value>> {
    if let Some(pool) = &state.db_pool {
        sqlx::query_scalar::<_, i32>("SELECT 1")
            .fetch_one(pool)
            .await
            .map_err(|e| AppError::internal(anyhow::anyhow!("database not ready: {e}")))?;
        Ok(Json(json!({ "status": "ok", "db": "ok" })))
    } else {
        Ok(Json(json!({ "status": "ok", "db": "memory" })))
    }
}

async fn metrics() -> impl IntoResponse {
    let total = HTTP_REQUESTS_TOTAL.load(Ordering::Relaxed);
    let body = format!(
        "# HELP http_requests_total Total HTTP requests handled.\n# TYPE http_requests_total counter\nhttp_requests_total {total}\n"
    );
    (
        StatusCode::OK,
        [("content-type", "text/plain; version=0.0.4")],
        body,
    )
}

async fn not_found_handler() -> impl IntoResponse {
    AppError::not_found()
}

async fn method_not_allowed_handler() -> impl IntoResponse {
    (
        StatusCode::METHOD_NOT_ALLOWED,
        Json(
            json!({ "error": { "code": "bad_request", "message": "method not allowed", "request_id": crate::error::current_request_id() } }),
        ),
    )
}
