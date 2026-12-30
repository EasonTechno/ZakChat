//! Media uploads (presigned PUT), completion, metadata/stable content URL,
//! server-side streaming proxy, delete, revocation and orphan cleanup.

use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::attachment::{
    Attachment, AttachmentPurpose, AttachmentStatus, AttachmentView, CompleteUploadRequest,
    CreateUploadRequest, CreateUploadResponse, UploadHeader,
};
use crate::models::user::User;
use crate::services::{sign_attachment, verify_media_content_token};
use crate::state::AppState;
use crate::storage::{ObjectBody, ObjectMeta};
use crate::validation::{
    normalize_mime_header, sanitize_file_name, validate_filename, validate_media_mime,
    validate_sha256,
};

const RATE_WINDOW_SECS: i64 = 60;

/// Maximum accepted upload size for a purpose, bounded by the global cap.
pub fn purpose_max_bytes(state: &AppState, purpose: AttachmentPurpose) -> i64 {
    let configured = match purpose {
        AttachmentPurpose::ChatImage | AttachmentPurpose::MomentImage => {
            state.config.media_max_image_bytes
        }
        AttachmentPurpose::Avatar => state.config.media_max_avatar_bytes,
        AttachmentPurpose::ChatFile => state.config.media_max_file_bytes,
    };
    configured.min(state.config.max_upload_size_bytes).max(1)
}

fn check_rate(state: &AppState, scope: &str, subject: &str, limit: u32) -> AppResult<()> {
    state.media_rate_limiter.check(
        &format!("{scope}:{subject}"),
        limit,
        RATE_WINDOW_SECS,
        Utc::now(),
    )
}

async fn delete_object_best_effort(
    state: &AppState,
    bucket: &str,
    key: &str,
    attachment_id: Uuid,
    context: &'static str,
) {
    if let Err(err) = state.storage.delete_object(bucket, key).await {
        tracing::warn!(
            error = %err,
            attachment_id = %attachment_id,
            context = %context,
            "failed to delete media object"
        );
    }
}

/// Best-effort refusal for an upload attempt whose snapshot was `pending`.
///
/// The row is transitioned `pending -> deleted` atomically; the corresponding
/// temporary upload object is removed **only** when this request performed
/// that transition. When a concurrent `complete_upload` already won the race,
/// the winning row and its immutable final object are left untouched: a
/// `ready` row returns the same idempotent view as a repeated complete and a
/// `deleted` row yields a conflict.
///
/// `written_key` is an object this request wrote itself (a unique random final
/// key that the database can never reference); it is always removed.
async fn refuse_pending_upload(
    state: &AppState,
    attachment: &Attachment,
    now: DateTime<Utc>,
    written_key: Option<&str>,
    refusal: AppError,
) -> AppResult<AttachmentView> {
    if let Some(key) = written_key {
        delete_object_best_effort(
            state,
            &attachment.bucket,
            key,
            attachment.id,
            "failed to delete rejected upload copy",
        )
        .await;
    }
    match state
        .repos
        .attachments
        .mark_deleted_if_pending(attachment.id, now)
        .await
    {
        Ok(Some(row)) => {
            delete_object_best_effort(
                state,
                &row.bucket,
                &row.object_key,
                row.id,
                "failed to delete rejected upload object",
            )
            .await;
            Err(refusal)
        }
        Ok(None) => match state.repos.attachments.find(attachment.id).await? {
            Some(current) if current.status == AttachmentStatus::Ready => {
                Ok(attachment_view(state, &current))
            }
            Some(current) if current.status == AttachmentStatus::Deleted => {
                Err(AppError::conflict("conflict", "附件已失效，请重新上传"))
            }
            Some(_) => Err(refusal),
            None => Err(AppError::not_found()),
        },
        Err(err) => {
            tracing::warn!(
                error = %err,
                attachment_id = %attachment.id,
                "failed to conditionally mark rejected upload as deleted"
            );
            // Without a confirmed Pending -> Deleted transition the row's
            // object must not be touched (it may belong to a concurrent
            // winner); a still-pending upload is reclaimed by the cleanup
            // worker after the orphan TTL.
            Err(refusal)
        }
    }
}

/// Rejects an upload whose bytes were already copied to `copied_key`: deletes
/// this request's copy first, then applies [`refuse_pending_upload`].
async fn discard_copied_upload(
    state: &AppState,
    attachment: &Attachment,
    copied_key: &str,
    now: DateTime<Utc>,
    refusal: AppError,
) -> AppResult<AttachmentView> {
    refuse_pending_upload(state, attachment, now, Some(copied_key), refusal).await
}

/// Validates object metadata against the upload declaration, MIME policy and
/// purpose size cap. Used for the cheap pre-flight HEAD of the temporary key
/// and repeated on the immutable final copy to keep the TOCTOU guarantee.
fn validate_upload_metadata(
    state: &AppState,
    att: &Attachment,
    meta: &ObjectMeta,
) -> AppResult<()> {
    let Some(actual_size) = meta.content_length else {
        return Err(AppError::validation("size_bytes", "无法确认上传的文件大小"));
    };
    if actual_size != att.size_bytes.max(0) as u64 {
        return Err(AppError::validation(
            "size_bytes",
            "上传的文件大小与声明不一致",
        ));
    }
    let actual_mime = normalize_mime_header(meta.content_type.as_deref().unwrap_or(""));
    if actual_mime != att.mime_type {
        return Err(AppError::validation(
            "mime_type",
            "上传的文件类型与声明不一致",
        ));
    }
    if validate_media_mime(att.purpose, &actual_mime).is_err() {
        return Err(AppError::validation("mime_type", "该文件类型不允许上传"));
    }
    if actual_size > purpose_max_bytes(state, att.purpose) as u64 {
        return Err(AppError::payload_too_large("上传的文件超过该用途大小上限"));
    }
    Ok(())
}

pub fn attachment_view(state: &AppState, attachment: &Attachment) -> AttachmentView {
    let (url, url_expires_at) = sign_attachment(state, attachment);
    AttachmentView {
        id: attachment.id,
        purpose: attachment.purpose,
        filename: attachment.original_filename.clone(),
        mime_type: attachment.mime_type.clone(),
        size_bytes: attachment.size_bytes,
        width: attachment.width,
        height: attachment.height,
        status: attachment.status,
        url,
        url_expires_at,
        created_at: attachment.created_at,
    }
}

pub async fn create_upload(
    state: &AppState,
    caller: &User,
    req: CreateUploadRequest,
) -> AppResult<CreateUploadResponse> {
    check_rate(
        state,
        "upload:create",
        &caller.id.to_string(),
        state.config.media_upload_rate_limit_per_min,
    )?;
    let filename = validate_filename(&req.filename)?;
    let mime_type = validate_media_mime(req.purpose, &req.mime_type)?;
    if req.size_bytes <= 0 {
        return Err(AppError::validation("size_bytes", "size_bytes 必须大于 0"));
    }
    let max_bytes = purpose_max_bytes(state, req.purpose);
    if req.size_bytes > max_bytes {
        return Err(AppError::payload_too_large(format!(
            "文件大小不能超过 {max_bytes} 字节"
        )));
    }
    let sha256 = match req.sha256.as_deref() {
        Some(v) if !v.trim().is_empty() => Some(validate_sha256(v)?),
        _ => None,
    };
    let now = Utc::now();
    let attachment_id = Uuid::new_v4();
    let bucket = state.config.s3.bucket.clone();
    let object_key = format!(
        "u/{}/{}/{}/{}",
        caller.id,
        req.purpose.as_str(),
        attachment_id,
        sanitize_file_name(&filename)
    );
    let expires_in = state.config.s3.upload_presign_ttl_secs;
    let presigned = state
        .storage
        .presign_put(&bucket, &object_key, expires_in)?;
    let mut headers = vec![UploadHeader {
        name: "Content-Type".into(),
        value: mime_type.clone(),
    }];
    for (name, value) in presigned.headers {
        headers.push(UploadHeader { name, value });
    }
    let attachment = Attachment {
        id: attachment_id,
        uploader_id: caller.id,
        purpose: req.purpose,
        bucket,
        object_key,
        original_filename: filename,
        mime_type,
        size_bytes: req.size_bytes,
        width: None,
        height: None,
        sha256,
        status: AttachmentStatus::Pending,
        created_at: now,
        completed_at: None,
        deleted_at: None,
    };
    state.repos.attachments.create(attachment).await?;
    Ok(CreateUploadResponse {
        attachment_id,
        upload_url: presigned.url,
        method: presigned.method,
        headers,
        expires_at: now + Duration::seconds(expires_in as i64),
    })
}

pub async fn complete_upload(
    state: &AppState,
    caller: &User,
    attachment_id: Uuid,
    req: CompleteUploadRequest,
) -> AppResult<AttachmentView> {
    check_rate(
        state,
        "upload:complete",
        &caller.id.to_string(),
        state.config.media_complete_rate_limit_per_min,
    )?;
    let Some(att) = state.repos.attachments.find(attachment_id).await? else {
        return Err(AppError::not_found());
    };
    if att.uploader_id != caller.id {
        return Err(AppError::forbidden("forbidden", "只有上传者可以完成该附件"));
    }
    match att.status {
        // Idempotent retry: a previously completed upload returns the same view.
        AttachmentStatus::Ready => return Ok(attachment_view(state, &att)),
        AttachmentStatus::Deleted => {
            return Err(AppError::conflict("conflict", "附件已失效，请重新上传"))
        }
        AttachmentStatus::Pending => {}
    }
    for (field, v) in [("width", req.width), ("height", req.height)] {
        if let Some(v) = v {
            if v <= 0 {
                return Err(AppError::validation(field, "尺寸必须大于 0"));
            }
        }
    }
    let sha256 = match req.sha256.as_deref() {
        Some(v) if !v.trim().is_empty() => Some(validate_sha256(v)?),
        _ => None,
    };
    let now = Utc::now();
    let ttl_secs = state.config.media_orphan_ttl_secs;
    if ttl_secs > 0 && (now - att.created_at).num_seconds() > ttl_secs {
        return refuse_pending_upload(
            state,
            &att,
            now,
            None,
            AppError::validation("attachment_id", "上传已过期，请重新上传"),
        )
        .await;
    }
    // Re-check the stored declaration against the current MIME policy.
    if let Err(err) = validate_media_mime(att.purpose, &att.mime_type) {
        return refuse_pending_upload(state, &att, now, None, err).await;
    }
    // Cheap pre-flight HEAD of the temporary key so obviously invalid uploads
    // (wrong size/content type, over the purpose cap) are rejected before
    // paying for a server-side copy. The copied final object is re-validated
    // below to preserve the TOCTOU guarantee.
    match state
        .storage
        .head_object(&att.bucket, &att.object_key)
        .await
    {
        Ok(Some(meta)) => {
            if let Err(err) = validate_upload_metadata(state, &att, &meta) {
                return refuse_pending_upload(state, &att, now, None, err).await;
            }
        }
        Ok(None) => {
            return refuse_pending_upload(
                state,
                &att,
                now,
                None,
                AppError::validation("object", "上传的文件不存在或尚未完成上传"),
            )
            .await;
        }
        Err(err) => return Err(err),
    }
    // Copy the uploaded object to a server-only immutable key BEFORE
    // validating it. No presigned URL is ever issued for the final key, so the
    // bytes that pass validation below cannot be replaced afterwards; the
    // original presigned PUT URL only ever targets the temporary key.
    let final_key = format!(
        "u/{}/{}/{}/final/{}/{}",
        att.uploader_id,
        att.purpose.as_str(),
        att.id,
        Uuid::new_v4(),
        sanitize_file_name(&att.original_filename)
    );
    match state
        .storage
        .copy_object(&att.bucket, &att.object_key, &final_key)
        .await
    {
        Ok(true) => {}
        Ok(false) => {
            return refuse_pending_upload(
                state,
                &att,
                now,
                None,
                AppError::validation("object", "上传的文件不存在或尚未完成上传"),
            )
            .await;
        }
        Err(err) => return Err(err),
    }
    let meta = match state.storage.head_object(&att.bucket, &final_key).await {
        Ok(Some(meta)) => meta,
        Ok(None) => {
            return discard_copied_upload(
                state,
                &att,
                &final_key,
                now,
                AppError::validation("object", "上传的文件不存在或尚未完成上传"),
            )
            .await;
        }
        Err(err) => {
            delete_object_best_effort(
                state,
                &att.bucket,
                &final_key,
                att.id,
                "failed to delete unverifiable upload copy",
            )
            .await;
            return Err(err);
        }
    };
    if let Err(err) = validate_upload_metadata(state, &att, &meta) {
        return discard_copied_upload(state, &att, &final_key, now, err).await;
    }
    let saved = match state
        .repos
        .attachments
        .complete(crate::models::attachment::CompleteAttachmentParams {
            id: attachment_id,
            uploader_id: caller.id,
            object_key: final_key.clone(),
            width: req.width,
            height: req.height,
            sha256,
            now,
        })
        .await
    {
        Ok(saved) => saved,
        Err(err) => {
            // The DB write failed, but the commit may have succeeded before
            // the error surfaced; re-read before touching the final object so
            // a committed `ready` row never points at a deleted object.
            match state.repos.attachments.find(attachment_id).await {
                Ok(Some(current)) if current.status == AttachmentStatus::Ready => {
                    if current.object_key != final_key {
                        delete_object_best_effort(
                            state,
                            &att.bucket,
                            &final_key,
                            att.id,
                            "failed to delete superseded upload copy",
                        )
                        .await;
                    }
                    return Ok(attachment_view(state, &current));
                }
                Ok(_) => {
                    delete_object_best_effort(
                        state,
                        &att.bucket,
                        &final_key,
                        att.id,
                        "failed to delete orphaned upload copy",
                    )
                    .await;
                }
                Err(find_err) => {
                    tracing::warn!(
                        error = %find_err,
                        attachment_id = %attachment_id,
                        "could not verify attachment state after complete error; keeping upload copy"
                    );
                }
            }
            return Err(err);
        }
    };
    match saved {
        Some(saved) => {
            // Drop the temporary presigned key once the row points at the
            // immutable final key so a later PUT through the still-valid
            // presigned URL cannot resurrect readable content.
            if saved.object_key != att.object_key {
                delete_object_best_effort(
                    state,
                    &saved.bucket,
                    &att.object_key,
                    saved.id,
                    "failed to delete replaced upload object",
                )
                .await;
            }
            Ok(attachment_view(state, &saved))
        }
        None => {
            delete_object_best_effort(
                state,
                &att.bucket,
                &final_key,
                att.id,
                "failed to delete superseded upload copy",
            )
            .await;
            match state.repos.attachments.find(attachment_id).await? {
                Some(current) if current.status == AttachmentStatus::Ready => {
                    Ok(attachment_view(state, &current))
                }
                Some(current) if current.status == AttachmentStatus::Deleted => {
                    Err(AppError::conflict("conflict", "附件已失效，请重新上传"))
                }
                _ => Err(AppError::not_found()),
            }
        }
    }
}

pub async fn get_attachment(
    state: &AppState,
    caller: &User,
    attachment_id: Uuid,
) -> AppResult<AttachmentView> {
    let Some(att) = state.repos.attachments.find(attachment_id).await? else {
        return Err(AppError::not_found());
    };
    if att.status == AttachmentStatus::Deleted
        || att.deleted_at.is_some()
        || state
            .repos
            .attachments
            .is_revoked_by_message(att.id)
            .await?
    {
        return Err(AppError::not_found());
    }
    if att.uploader_id != caller.id {
        return Err(AppError::forbidden("forbidden", "无权访问该附件"));
    }
    Ok(attachment_view(state, &att))
}

pub async fn delete_attachment(
    state: &AppState,
    caller: &User,
    attachment_id: Uuid,
) -> AppResult<()> {
    let Some(att) = state.repos.attachments.find(attachment_id).await? else {
        return Err(AppError::not_found());
    };
    if att.uploader_id != caller.id {
        return Err(AppError::forbidden("forbidden", "只有上传者可以删除该附件"));
    }
    if att.status == AttachmentStatus::Deleted {
        return Ok(());
    }
    if state.repos.attachments.is_linked(att.id).await? {
        return Err(AppError::conflict(
            "conflict",
            "附件已被消息或动态引用，不能删除",
        ));
    }
    let deleted = state
        .repos
        .attachments
        .mark_deleted(att.id, Utc::now())
        .await?
        .ok_or_else(AppError::not_found)?;
    delete_object_best_effort(
        state,
        &deleted.bucket,
        &deleted.object_key,
        deleted.id,
        "failed to delete attachment object",
    )
    .await;
    Ok(())
}

/// Result of resolving a content-proxy request.
pub struct MediaContent {
    pub attachment: Attachment,
    pub etag: String,
    pub not_modified: bool,
    pub body: Option<ObjectBody>,
}

fn etag_for(attachment: &Attachment) -> String {
    match attachment.sha256.as_deref() {
        Some(sha) if !sha.trim().is_empty() => format!("\"{}\"", sha.trim()),
        _ => format!("\"{}\"", attachment.id),
    }
}

fn if_none_match_matches(header: &str, etag: &str) -> bool {
    header.split(',').any(|candidate| {
        let value = candidate.trim().trim_start_matches("W/").trim();
        value == "*" || value == etag
    })
}

/// Serves attachment bytes through the API.
///
/// Access is granted either by a valid stable media token (embedded in DTO
/// URLs, usable by image loaders that cannot send headers) or by an
/// authenticated caller allowed to view the attachment (uploader, avatar,
/// conversation member, or allowed moment viewer).
///
/// Revoked attachments (message recalled/deleted) are consistently reported as
/// `404 not_found` before any ETag revalidation or body streaming, regardless
/// of token/Bearer/anonymous/HEAD access.
pub async fn get_content(
    state: &AppState,
    caller: Option<&User>,
    attachment_id: Uuid,
    token: Option<&str>,
    if_none_match: Option<&str>,
    client_ip: &str,
) -> AppResult<MediaContent> {
    let token_ok = token
        .map(|t| verify_media_content_token(state, attachment_id, t))
        .unwrap_or(false);
    if token.is_some_and(|t| !t.trim().is_empty()) && !token_ok {
        return Err(AppError::forbidden("forbidden", "媒体访问签名无效或已过期"));
    }
    let Some(att) = state.repos.attachments.find(attachment_id).await? else {
        if caller.is_none() && !token_ok {
            return Err(AppError::unauthorized());
        }
        return Err(AppError::not_found());
    };
    if att.status != AttachmentStatus::Ready || att.deleted_at.is_some() {
        return Err(AppError::not_found());
    }
    if state
        .repos
        .attachments
        .is_revoked_by_message(attachment_id)
        .await?
    {
        return Err(AppError::not_found());
    }
    // Avatars are public profile images: any signed-in or anonymous viewer may
    // load them (many image loaders cannot send Authorization headers, and
    // avatars are surfaced across friends/groups/moments). Non-avatar media
    // still requires the stable token or the visibility permission check.
    let public_avatar = att.purpose == AttachmentPurpose::Avatar;
    if !token_ok && !public_avatar {
        let Some(user) = caller else {
            return Err(AppError::unauthorized());
        };
        if !state
            .repos
            .attachments
            .is_visible_to_user(attachment_id, user.id)
            .await?
        {
            return Err(AppError::forbidden("forbidden", "无权访问该附件"));
        }
    }
    let etag = etag_for(&att);
    if let Some(inm) = if_none_match {
        if if_none_match_matches(inm, &etag) {
            // Cached revalidations are cheap and do not consume the content
            // rate-limit budget, so normal image loaders are not throttled.
            return Ok(MediaContent {
                attachment: att,
                etag,
                not_modified: true,
                body: None,
            });
        }
    }
    let rate_key = match caller {
        Some(user) => format!("content:u:{}", user.id),
        None => format!("content:ip:{}", client_ip),
    };
    state.media_rate_limiter.check(
        &rate_key,
        state.config.media_content_rate_limit_per_min,
        RATE_WINDOW_SECS,
        Utc::now(),
    )?;
    let body = state
        .storage
        .get_object(&att.bucket, &att.object_key)
        .await?;
    Ok(MediaContent {
        attachment: att,
        etag,
        not_modified: false,
        body: Some(body),
    })
}

/// Invalidates expired pending uploads and unlinked/revoked message attachments
/// older than `media_orphan_ttl_secs` (best-effort object deletion), plus
/// ready `avatar`/`moment_image` uploads that were never referenced by any
/// user/group avatar or moment media row.
pub async fn cleanup_orphan_attachments(
    state: &AppState,
    now: DateTime<Utc>,
    batch_limit: i64,
) -> usize {
    let ttl = state.config.media_orphan_ttl_secs;
    if ttl <= 0 {
        return 0;
    }
    let cutoff = now - Duration::seconds(ttl);
    let limit = batch_limit.max(1);
    let mut cleaned = 0usize;

    let pending = match state
        .repos
        .attachments
        .list_expired_pending(cutoff, limit)
        .await
    {
        Ok(items) => items,
        Err(err) => {
            tracing::warn!(error = %err, "failed to list expired pending attachments");
            Vec::new()
        }
    };
    for att in pending {
        if let Ok(Some(row)) = state
            .repos
            .attachments
            .mark_deleted_if_pending(att.id, now)
            .await
        {
            delete_object_best_effort(
                state,
                &row.bucket,
                &row.object_key,
                row.id,
                "failed to delete expired pending upload object",
            )
            .await;
            cleaned += 1;
        }
    }

    let orphans = match state
        .repos
        .attachments
        .list_unlinked_ready_message_attachments(cutoff, limit)
        .await
    {
        Ok(items) => items,
        Err(err) => {
            tracing::warn!(error = %err, "failed to list orphaned message attachments");
            Vec::new()
        }
    };
    for att in orphans {
        if let Ok(Some(row)) = state.repos.attachments.mark_deleted(att.id, now).await {
            delete_object_best_effort(
                state,
                &row.bucket,
                &row.object_key,
                row.id,
                "failed to delete orphaned attachment object",
            )
            .await;
            cleaned += 1;
        }
    }

    let aux_orphans = match state
        .repos
        .attachments
        .list_unlinked_ready_aux_attachments(cutoff, limit)
        .await
    {
        Ok(items) => items,
        Err(err) => {
            tracing::warn!(error = %err, "failed to list orphaned aux attachments");
            Vec::new()
        }
    };
    for att in aux_orphans {
        if let Ok(Some(row)) = state.repos.attachments.mark_deleted(att.id, now).await {
            delete_object_best_effort(
                state,
                &row.bucket,
                &row.object_key,
                row.id,
                "failed to delete orphaned aux attachment object",
            )
            .await;
            cleaned += 1;
        }
    }

    // Sweep stale temporary upload objects for completed/deleted attachments.
    // A presigned PUT URL stays valid until its TTL elapses and can recreate
    // the original temporary key after complete/delete, leaving an object no
    // API path can read. Once the presign TTL has passed no further PUT is
    // possible, so the derived temporary key can be removed safely.
    let presign_ttl = state.config.s3.upload_presign_ttl_secs as i64;
    let temp_cutoff = now - Duration::seconds(presign_ttl.saturating_add(60));
    let sweep = match state
        .repos
        .attachments
        .list_non_pending_attachments_created_before(temp_cutoff, limit)
        .await
    {
        Ok(items) => items,
        Err(err) => {
            tracing::warn!(error = %err, "failed to list attachments for temp-key sweep");
            Vec::new()
        }
    };
    let mut temp_swept = 0usize;
    for att in sweep {
        let temp_key = format!(
            "u/{}/{}/{}/{}",
            att.uploader_id,
            att.purpose.as_str(),
            att.id,
            sanitize_file_name(&att.original_filename)
        );
        if att.object_key == temp_key && att.status == AttachmentStatus::Ready {
            // Legacy ready rows created before the immutable final key
            // migration still serve bytes from the temporary key; keep it.
            continue;
        }
        if let Err(err) = state.storage.delete_object(&att.bucket, &temp_key).await {
            tracing::warn!(
                error = %err,
                attachment_id = %att.id,
                "failed to delete stale upload temporary object"
            );
        } else {
            temp_swept += 1;
        }
    }
    if temp_swept > 0 {
        tracing::info!(
            temp_swept,
            "media cleanup swept stale temporary upload objects"
        );
    }
    if cleaned > 0 {
        tracing::info!(
            cleaned,
            "media orphan cleanup invalidated stale attachments"
        );
    }
    cleaned
}
