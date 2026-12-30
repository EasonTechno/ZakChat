use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "attachment_purpose", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum AttachmentPurpose {
    ChatImage,
    ChatFile,
    Avatar,
    MomentImage,
}

impl AttachmentPurpose {
    pub fn as_str(&self) -> &'static str {
        match self {
            AttachmentPurpose::ChatImage => "chat_image",
            AttachmentPurpose::ChatFile => "chat_file",
            AttachmentPurpose::Avatar => "avatar",
            AttachmentPurpose::MomentImage => "moment_image",
        }
    }

    pub fn requires_image_mime(&self) -> bool {
        !matches!(self, AttachmentPurpose::ChatFile)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "attachment_status", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum AttachmentStatus {
    Pending,
    Ready,
    Deleted,
}

#[derive(Debug, Clone, FromRow)]
pub struct Attachment {
    pub id: Uuid,
    pub uploader_id: Uuid,
    pub purpose: AttachmentPurpose,
    pub bucket: String,
    pub object_key: String,
    pub original_filename: String,
    pub mime_type: String,
    pub size_bytes: i64,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub sha256: Option<String>,
    pub status: AttachmentStatus,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub deleted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttachmentView {
    pub id: Uuid,
    pub purpose: AttachmentPurpose,
    pub filename: String,
    pub mime_type: String,
    pub size_bytes: i64,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub status: AttachmentStatus,
    pub url: Option<String>,
    pub url_expires_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageAttachmentView {
    pub id: Uuid,
    pub purpose: AttachmentPurpose,
    pub filename: String,
    pub mime_type: String,
    pub size_bytes: i64,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub url: Option<String>,
    pub url_expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UploadHeader {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateUploadRequest {
    pub purpose: AttachmentPurpose,
    pub filename: String,
    pub mime_type: String,
    pub size_bytes: i64,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateUploadResponse {
    pub attachment_id: Uuid,
    pub upload_url: String,
    pub method: String,
    pub headers: Vec<UploadHeader>,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct CompleteUploadRequest {
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub sha256: Option<String>,
}

/// Inputs for atomically marking a pending upload ready and pointing it at its
/// immutable final object key.
#[derive(Debug, Clone)]
pub struct CompleteAttachmentParams {
    pub id: Uuid,
    pub uploader_id: Uuid,
    pub object_key: String,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub sha256: Option<String>,
    pub now: DateTime<Utc>,
}
