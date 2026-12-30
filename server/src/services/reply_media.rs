//! Host-side publishing of workspace files as AI reply attachments.
//!
//! AI replies can attach files/images through two equivalent paths:
//! - Pi/agent tool `workspace_send_file` (executed through the gateway ->
//!   worker tool endpoint, which calls [`publish_workspace_file`]);
//! - structured reply payloads (`{"text":...,"attachments":[{"path":...}]}`)
//!   emitted by the BYOK engine or the Pi final event.
//!
//! The file always comes from the contact's isolated workspace, is size
//! checked, uploaded server-side to object storage (`ObjectStorage::put_object`),
//! and recorded as a ready `chat_image` / `chat_file` attachment owned by the
//! contact so `persist_outgoing` / media access checks work unchanged (stable
//! `/api/v1/media/{id}/content?token=...` download URL).

use chrono::{DateTime, Duration, Utc};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::attachment::{Attachment, AttachmentPurpose, AttachmentStatus};
use crate::services::media::purpose_max_bytes;
use crate::services::reply::ReplyAttachmentSpec;
use crate::state::AppState;
use crate::validation::{sanitize_file_name, validate_filename, validate_media_mime};

pub const MAX_REPLY_ATTACHMENTS: usize = 9;
/// Max unlinked ready attachments a contact may accumulate before new ones are
/// rejected (orphans from failed/cancelled runs are also GC'd after 24h).
const MAX_UNLINKED_PER_CONTACT: usize = 32;
const ORPHAN_GC_AGE_SECS: i64 = 24 * 3600;

fn mime_and_purpose(rel_path: &str) -> (&'static str, AttachmentPurpose) {
    let file_name = rel_path.rsplit('/').next().unwrap_or("");
    let ext = match file_name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => ext.trim().to_ascii_lowercase(),
        _ => String::new(),
    };
    match ext.as_str() {
        "png" => ("image/png", AttachmentPurpose::ChatImage),
        "jpg" | "jpeg" => ("image/jpeg", AttachmentPurpose::ChatImage),
        "gif" => ("image/gif", AttachmentPurpose::ChatImage),
        "webp" => ("image/webp", AttachmentPurpose::ChatImage),
        "bmp" => ("image/bmp", AttachmentPurpose::ChatImage),
        "pdf" => ("application/pdf", AttachmentPurpose::ChatFile),
        "txt" => ("text/plain", AttachmentPurpose::ChatFile),
        "md" => ("text/markdown", AttachmentPurpose::ChatFile),
        "json" => ("application/json", AttachmentPurpose::ChatFile),
        "csv" => ("text/csv", AttachmentPurpose::ChatFile),
        "zip" => ("application/zip", AttachmentPurpose::ChatFile),
        "mp3" => ("audio/mpeg", AttachmentPurpose::ChatFile),
        "mp4" => ("video/mp4", AttachmentPurpose::ChatFile),
        _ => ("application/octet-stream", AttachmentPurpose::ChatFile),
    }
}

async fn ensure_active_contact(state: &AppState, contact_id: Uuid) -> AppResult<()> {
    match state
        .repos
        .virtual_contacts
        .find_virtual_contact(contact_id)
        .await?
    {
        Some((user, _)) if user.deleted_at.is_none() => Ok(()),
        Some(_) => Err(AppError::conflict(
            "virtual_contact_deleted",
            "该账号已注销",
        )),
        None => Err(AppError::not_found()),
    }
}

/// Marks unlinked ready `chat_*` attachments of `contact_id` as deleted
/// (orphan GC on virtual-contact deletion or after 24h). Returns cleaned count.
pub async fn cleanup_unlinked_attachments(
    state: &AppState,
    contact_id: Uuid,
    older_than: Option<DateTime<Utc>>,
) -> usize {
    let now = Utc::now();
    let mut cleaned = 0usize;
    let Ok(list) = state.repos.attachments.list_by_uploader(contact_id).await else {
        return 0;
    };
    for att in list {
        if att.status != AttachmentStatus::Ready
            || att.deleted_at.is_some()
            || !matches!(
                att.purpose,
                AttachmentPurpose::ChatImage | AttachmentPurpose::ChatFile
            )
        {
            continue;
        }
        if let Some(cutoff) = older_than {
            if att.created_at >= cutoff {
                continue;
            }
        }
        if state
            .repos
            .attachments
            .is_linked(att.id)
            .await
            .unwrap_or(true)
        {
            continue;
        }
        match state.repos.attachments.mark_deleted(att.id, now).await {
            Ok(Some(row)) => {
                if let Err(err) = state
                    .storage
                    .delete_object(&row.bucket, &row.object_key)
                    .await
                {
                    tracing::warn!(
                        error = %err,
                        attachment_id = %row.id,
                        "failed to delete unlinked AI attachment object"
                    );
                }
                cleaned += 1;
            }
            Ok(None) => {}
            Err(err) => {
                tracing::warn!(
                    error = %err,
                    attachment_id = %att.id,
                    "failed to mark unlinked AI attachment deleted"
                );
            }
        }
    }
    cleaned
}

async fn enforce_unlinked_quota(state: &AppState, contact_id: Uuid) -> AppResult<()> {
    cleanup_unlinked_attachments(
        state,
        contact_id,
        Some(Utc::now() - Duration::seconds(ORPHAN_GC_AGE_SECS)),
    )
    .await;
    let Ok(list) = state.repos.attachments.list_by_uploader(contact_id).await else {
        return Ok(());
    };
    let mut unlinked = 0usize;
    for att in list {
        if att.status != AttachmentStatus::Ready
            || att.deleted_at.is_some()
            || !matches!(
                att.purpose,
                AttachmentPurpose::ChatImage | AttachmentPurpose::ChatFile
            )
        {
            continue;
        }
        if !state
            .repos
            .attachments
            .is_linked(att.id)
            .await
            .unwrap_or(true)
        {
            unlinked += 1;
        }
    }
    if unlinked >= MAX_UNLINKED_PER_CONTACT {
        return Err(AppError::validation(
            "path",
            "附件数量过多，请稍后重试或清理未发送的附件",
        ));
    }
    Ok(())
}

/// Reads `rel_path` from the contact workspace and publishes it as a ready
/// attachment owned by the contact. Returns the stored attachment row.
pub async fn publish_workspace_file(
    state: &AppState,
    contact_id: Uuid,
    rel_path: &str,
    _caption: Option<&str>,
) -> AppResult<Attachment> {
    ensure_active_contact(state, contact_id).await?;
    if rel_path.trim().is_empty() {
        return Err(AppError::validation("path", "工作区路径不能为空"));
    }
    enforce_unlinked_quota(state, contact_id).await?;
    let store = state.workspace.clone();
    let path_owned = rel_path.trim().to_string();
    let file = tokio::task::spawn_blocking(move || store.read_file(contact_id, &path_owned))
        .await
        .map_err(|e| AppError::internal(anyhow::anyhow!("workspace read task failed: {e}")))?
        .map_err(crate::services::workspace::workspace_error_to_app_error)?;
    let size = file.bytes.len() as i64;
    if size <= 0 {
        return Err(AppError::validation("path", "文件为空，无法发送"));
    }
    let base_name = file.path.rsplit('/').next().unwrap_or("file");
    let filename: String = validate_filename(base_name)?.chars().take(200).collect();
    let (mime, purpose) = mime_and_purpose(&file.path);
    let mime_type = validate_media_mime(purpose, mime)?;
    let max_bytes = purpose_max_bytes(state, purpose);
    if size > max_bytes {
        return Err(AppError::payload_too_large(format!(
            "文件大小不能超过 {max_bytes} 字节"
        )));
    }
    let now = Utc::now();
    let attachment_id = Uuid::new_v4();
    let bucket = state.config.s3.bucket.clone();
    let object_key = format!(
        "u/{}/{}/{}/{}",
        contact_id,
        purpose.as_str(),
        attachment_id,
        sanitize_file_name(&filename)
    );
    let sha256 = hex::encode(Sha256::digest(&file.bytes));
    state
        .storage
        .put_object(
            &bucket,
            &object_key,
            &mime_type,
            bytes::Bytes::from(file.bytes),
        )
        .await?;
    let attachment = Attachment {
        id: attachment_id,
        uploader_id: contact_id,
        purpose,
        bucket,
        object_key,
        original_filename: filename,
        mime_type,
        size_bytes: size,
        width: None,
        height: None,
        sha256: Some(sha256),
        status: AttachmentStatus::Ready,
        created_at: now,
        completed_at: Some(now),
        deleted_at: None,
    };
    state.repos.attachments.create(attachment.clone()).await?;
    Ok(attachment)
}

/// Worker/sandbox tool `workspace_send_file`: publishes a workspace file as
/// an attachment and returns `{ok:true,output:{attachment_id,...}}`.
pub async fn workspace_send_file_tool(state: &AppState, contact_id: Uuid, args: &Value) -> Value {
    let Some(path) = args
        .get("path")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|p| !p.is_empty())
    else {
        return json!({
            "ok": false,
            "error": {"code": "invalid_args", "message": "`path` must be a non-empty workspace path"}
        });
    };
    let caption = args.get("caption").and_then(|v| v.as_str());
    match publish_workspace_file(state, contact_id, path, caption).await {
        Ok(att) => json!({
            "ok": true,
            "output": {
                "attachment_id": att.id,
                "filename": att.original_filename,
                "mime_type": att.mime_type,
                "size_bytes": att.size_bytes,
                "purpose": att.purpose.as_str(),
            }
        }),
        Err(err) => {
            let message = err.body(crate::error::current_request_id()).error.message;
            let code = err.code();
            json!({
                "ok": false,
                "error": {"code": code, "message": message}
            })
        }
    }
}

/// Resolves reply-engine attachment specs (workspace paths and/or attachment
/// ids owned by the contact) into attachment rows, skipping invalid entries
/// (a bad path never crashes the reply; the text is still delivered).
pub async fn resolve_reply_attachments(
    state: &AppState,
    contact_id: Uuid,
    specs: &[ReplyAttachmentSpec],
) -> Vec<Attachment> {
    let mut out: Vec<Attachment> = Vec::new();
    let mut seen_ids: Vec<Uuid> = Vec::new();
    let mut seen_paths: Vec<String> = Vec::new();
    for spec in specs {
        if out.len() >= MAX_REPLY_ATTACHMENTS {
            break;
        }
        if let Some(path) = spec
            .path
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty())
        {
            if seen_paths.iter().any(|p| p == path) {
                continue;
            }
            seen_paths.push(path.to_string());
            match publish_workspace_file(state, contact_id, path, spec.caption.as_deref()).await {
                Ok(att) => {
                    if !seen_ids.contains(&att.id) {
                        seen_ids.push(att.id);
                        out.push(att);
                    }
                }
                Err(err) => {
                    tracing::warn!(
                        error = %err.code(),
                        contact_id = %contact_id,
                        path = %path,
                        "skipping AI reply attachment: workspace file could not be published"
                    );
                }
            }
            continue;
        }
        let Some(att_id) = spec.attachment_id else {
            continue;
        };
        if seen_ids.contains(&att_id) {
            continue;
        }
        let Ok(Some(att)) = state.repos.attachments.find(att_id).await else {
            continue;
        };
        let usable = att.uploader_id == contact_id
            && att.status == AttachmentStatus::Ready
            && att.deleted_at.is_none()
            && matches!(
                att.purpose,
                AttachmentPurpose::ChatImage | AttachmentPurpose::ChatFile
            )
            && !state
                .repos
                .attachments
                .is_linked(att.id)
                .await
                .unwrap_or(true);
        if usable {
            seen_ids.push(att.id);
            out.push(att);
        }
    }
    out
}
