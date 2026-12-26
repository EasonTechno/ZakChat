use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::models::user::UserSummary;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "moment_visibility", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum MomentVisibility {
    Friends,
    Public,
}

#[derive(Debug, Clone, FromRow)]
pub struct Moment {
    pub id: Uuid,
    pub author_id: Uuid,
    pub content: String,
    pub visibility: MomentVisibility,
    pub media_count: i16,
    pub like_count: i32,
    pub comment_count: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, FromRow)]
pub struct MomentMedia {
    pub id: Uuid,
    pub moment_id: Uuid,
    pub attachment_id: Uuid,
    pub position: i16,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct MomentComment {
    pub id: Uuid,
    pub moment_id: Uuid,
    pub author_id: Uuid,
    pub reply_to_comment_id: Option<Uuid>,
    pub content: String,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MomentMediaView {
    pub attachment_id: Uuid,
    pub position: i16,
    pub url: Option<String>,
    pub url_expires_at: Option<DateTime<Utc>>,
    pub width: Option<i32>,
    pub height: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MomentView {
    pub id: Uuid,
    pub author: UserSummary,
    pub content: String,
    pub visibility: MomentVisibility,
    pub media: Vec<MomentMediaView>,
    pub like_count: i32,
    pub comment_count: i32,
    pub liked_by_me: bool,
    pub is_mine: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MomentListResponse {
    pub items: Vec<MomentView>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MomentLikeResponse {
    pub moment_id: Uuid,
    pub liked_by_me: bool,
    pub like_count: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MomentCommentView {
    pub id: Uuid,
    pub moment_id: Uuid,
    pub author: UserSummary,
    pub content: Option<String>,
    pub reply_to_comment_id: Option<Uuid>,
    pub deleted: bool,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MomentCommentListResponse {
    pub items: Vec<MomentCommentView>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MomentMediaInput {
    pub attachment_id: Uuid,
    pub width: Option<i32>,
    pub height: Option<i32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateMomentRequest {
    pub content: Option<String>,
    #[serde(default)]
    pub media: Vec<MomentMediaInput>,
    pub visibility: Option<MomentVisibility>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct FeedQuery {
    pub limit: Option<i64>,
    pub cursor: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateCommentRequest {
    pub content: String,
    pub reply_to_comment_id: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ListQuery {
    pub limit: Option<i64>,
    pub cursor: Option<String>,
}
