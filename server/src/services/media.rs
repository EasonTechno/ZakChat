//! Media uploads (presigned PUT), completion, metadata/stable content URL,
//! server-side streaming proxy, delete.

use chrono::Utc;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::attachment::{
    Attachment, AttachmentPurpose, AttachmentStatus, AttachmentView, CompleteUploadRequest,
    CreateUploadRequest, CreateUploadResponse, UploadHeader,
};
use crate::models::user::User;
use crate::services::{sign_attachment, verify_media_content_token};
use crate::state::AppState;
use crate::storage::ObjectBody;
use crate::validation::{
    sanitize_file_name, validate_filename, validate_mime_type, validate_sha256,
};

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
    let filename = validate_filename(&req.filename)?;
    let mime_type = validate_mime_type(&req.mime_type)?;
    if req.purpose.requires_image_mime() && !mime_type.starts_with("image/") {
        return Err(AppError::validation("mime_type", "该用途要求 image/* 类型"));
    }
    if req.size_bytes <= 0 {
        return Err(AppError::validation("size_bytes", "size_bytes 必须大于 0"));
    }
    if req.size_bytes > state.config.max_upload_size_bytes {
        return Err(AppError::payload_too_large(format!(
            "文件大小不能超过 {} 字节",
            state.config.max_upload_size_bytes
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
        expires_at: now + chrono::Duration::seconds(expires_in as i64),
    })
}

pub async fn complete_upload(
    state: &AppState,
    caller: &User,
    attachment_id: Uuid,
    req: CompleteUploadRequest,
) -> AppResult<AttachmentView> {
    let Some(att) = state.repos.attachments.find(attachment_id).await? else {
        return Err(AppError::not_found());
    };
    if att.uploader_id != caller.id {
        return Err(AppError::forbidden("forbidden", "只有上传者可以完成该附件"));
    }
    if att.status == AttachmentStatus::Deleted {
        return Err(AppError::conflict("conflict", "附件已删除"));
    }
    if att.status == AttachmentStatus::Ready {
        return Err(AppError::conflict("conflict", "附件已完成上传"));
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
    let saved = state
        .repos
        .attachments
        .complete(attachment_id, caller.id, req.width, req.height, sha256, now)
        .await?
        .ok_or_else(AppError::not_found)?;
    Ok(attachment_view(state, &saved))
}

pub async fn get_attachment(
    state: &AppState,
    caller: &User,
    attachment_id: Uuid,
) -> AppResult<AttachmentView> {
    let Some(att) = state.repos.attachments.find(attachment_id).await? else {
        return Err(AppError::not_found());
    };
    if att.status == AttachmentStatus::Deleted {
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
    state
        .repos
        .attachments
        .mark_deleted(att.id, Utc::now())
        .await?
        .ok_or_else(AppError::not_found)?;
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
pub async fn get_content(
    state: &AppState,
    caller: Option<&User>,
    attachment_id: Uuid,
    token: Option<&str>,
    if_none_match: Option<&str>,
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
            return Ok(MediaContent {
                attachment: att,
                etag,
                not_modified: true,
                body: None,
            });
        }
    }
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

#[allow(dead_code)]
fn _unused(_: AttachmentPurpose, _: Option<crate::models::user::UserSummary>) {}
