//! Moments: publish (text + 0-9 images), feed, user moments, likes, comments.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::cursor::{decode_moment_cursor, decode_offset, encode_moment_cursor, encode_offset};
use crate::error::{AppError, AppResult};
use crate::models::attachment::{Attachment, AttachmentPurpose, AttachmentStatus};
use crate::models::friend::FriendshipStatus;
use crate::models::moment::{
    CreateCommentRequest, CreateMomentRequest, FeedQuery, ListQuery, Moment, MomentComment,
    MomentCommentListResponse, MomentCommentView, MomentLikeResponse, MomentListResponse,
    MomentMedia, MomentMediaView, MomentView,
};
use crate::models::user::UserSummary;
use crate::models::user::{Relationship, User, UserListResponse};
use crate::services::{make_sync_event, publish_realtime, sign_attachment, user_summaries};
use crate::state::AppState;
use crate::validation::{
    validate_optional_text, validate_text, MOMENT_CONTENT_MAX, MOMENT_MEDIA_MAX,
};

async fn build_moment_views(
    state: &AppState,
    viewer_id: Uuid,
    moments: &[Moment],
) -> AppResult<Vec<MomentView>> {
    if moments.is_empty() {
        return Ok(Vec::new());
    }
    let author_ids: Vec<Uuid> = moments.iter().map(|m| m.author_id).collect();
    let mut unique = author_ids.clone();
    unique.sort();
    unique.dedup();
    let users = state.repos.users.find_users_by_ids(&unique).await?;
    let mut summaries = user_summaries(state, &users).await?;
    let moment_ids: Vec<Uuid> = moments.iter().map(|m| m.id).collect();
    let media_rows = state
        .repos
        .moments
        .list_media_for_moments(&moment_ids)
        .await?;
    let attachment_ids: Vec<Uuid> = media_rows.iter().map(|m| m.attachment_id).collect();
    let attachments = state.repos.attachments.find_many(&attachment_ids).await?;
    let attachment_map: std::collections::HashMap<Uuid, Attachment> =
        attachments.into_iter().map(|a| (a.id, a)).collect();
    let mut views = Vec::with_capacity(moments.len());
    for moment in moments {
        let Some(author) = summaries.remove(&moment.author_id) else {
            return Err(AppError::internal(anyhow::anyhow!("moment author missing")));
        };
        // re-insert because multiple moments may share an author
        summaries.insert(moment.author_id, author.clone());
        let media: Vec<MomentMediaView> = media_rows
            .iter()
            .filter(|m| m.moment_id == moment.id)
            .map(|m| {
                let signed = attachment_map
                    .get(&m.attachment_id)
                    .map(|a| sign_attachment(state, a))
                    .unwrap_or((None, None));
                MomentMediaView {
                    attachment_id: m.attachment_id,
                    position: m.position,
                    url: signed.0,
                    url_expires_at: signed.1,
                    width: m.width,
                    height: m.height,
                }
            })
            .collect();
        let liked_by_me = state.repos.moments.has_liked(moment.id, viewer_id).await?;
        views.push(MomentView {
            id: moment.id,
            author,
            content: moment.content.clone(),
            visibility: moment.visibility,
            media,
            like_count: moment.like_count,
            comment_count: moment.comment_count,
            liked_by_me,
            is_mine: moment.author_id == viewer_id,
            created_at: moment.created_at,
            updated_at: moment.updated_at,
        });
    }
    Ok(views)
}

async fn friend_ids(state: &AppState, user_id: Uuid, now: DateTime<Utc>) -> Vec<Uuid> {
    match state
        .repos
        .friendships
        .list_for_user(user_id, None, Some(FriendshipStatus::Accepted), 10_000, 0)
        .await
    {
        Ok((rows, _)) => rows
            .into_iter()
            .map(|f| {
                if f.requester_id == user_id {
                    f.addressee_id
                } else {
                    f.requester_id
                }
            })
            .collect(),
        Err(err) => {
            tracing::error!(error = %err, "friend ids lookup failed");
            let _ = now;
            vec![]
        }
    }
}

async fn is_friend(state: &AppState, a: Uuid, b: Uuid) -> bool {
    state
        .repos
        .friendships
        .find_pair(a, b)
        .await
        .ok()
        .flatten()
        .map(|f| f.status == FriendshipStatus::Accepted)
        .unwrap_or(false)
}

async fn can_view(state: &AppState, viewer_id: Uuid, moment: &Moment) -> AppResult<bool> {
    if moment.author_id == viewer_id {
        return Ok(true);
    }
    match moment.visibility {
        crate::models::moment::MomentVisibility::Public => Ok(true),
        crate::models::moment::MomentVisibility::Friends => {
            Ok(is_friend(state, moment.author_id, viewer_id).await)
        }
    }
}

async fn load_visible_moment(
    state: &AppState,
    viewer_id: Uuid,
    moment_id: Uuid,
) -> AppResult<Moment> {
    let moment = state
        .repos
        .moments
        .find_moment(moment_id)
        .await?
        .ok_or_else(AppError::not_found)?;
    if !can_view(state, viewer_id, &moment).await? {
        return Err(AppError::not_found());
    }
    Ok(moment)
}

pub async fn create_moment(
    state: &AppState,
    caller: &User,
    req: CreateMomentRequest,
) -> AppResult<MomentView> {
    let content = validate_optional_text("content", req.content.as_deref(), MOMENT_CONTENT_MAX)?
        .map(|c| c.trim().to_string())
        .unwrap_or_default();
    let media_inputs = req.media;
    if content.is_empty() && media_inputs.is_empty() {
        return Err(AppError::validation(
            "content",
            "content 与 media 至少提供其一",
        ));
    }
    if media_inputs.len() > MOMENT_MEDIA_MAX {
        return Err(AppError::too_many_attachments(format!(
            "动态最多 {MOMENT_MEDIA_MAX} 张图片"
        )));
    }
    let mut attachment_ids: Vec<Uuid> = media_inputs.iter().map(|m| m.attachment_id).collect();
    let mut unique_ids = attachment_ids.clone();
    unique_ids.sort();
    unique_ids.dedup();
    if unique_ids.len() != attachment_ids.len() {
        return Err(AppError::validation("media", "不能重复使用同一附件"));
    }
    attachment_ids.clear();
    let found = state.repos.attachments.find_many(&unique_ids).await?;
    let map: std::collections::HashMap<Uuid, Attachment> =
        found.into_iter().map(|a| (a.id, a)).collect();
    for input in &media_inputs {
        let Some(att) = map.get(&input.attachment_id) else {
            return Err(AppError::validation("media", "附件不存在"));
        };
        if att.uploader_id != caller.id {
            return Err(AppError::forbidden("forbidden", "不能使用他人的附件"));
        }
        if att.purpose != AttachmentPurpose::MomentImage || att.status != AttachmentStatus::Ready {
            return Err(AppError::validation(
                "media",
                "动态图片必须是已完成的 moment_image 附件",
            ));
        }
        if state.repos.attachments.is_linked(att.id).await? {
            return Err(AppError::validation("media", "附件已被其他消息或动态使用"));
        }
        for (field, v) in [("width", input.width), ("height", input.height)] {
            if let Some(v) = v {
                if !(1..=100_000).contains(&v) {
                    return Err(AppError::validation(field, "图片尺寸超出范围"));
                }
            }
        }
    }
    let now = Utc::now();
    let moment_id = Uuid::new_v4();
    let visibility = req
        .visibility
        .unwrap_or(crate::models::moment::MomentVisibility::Friends);
    let moment = Moment {
        id: moment_id,
        author_id: caller.id,
        content: content.clone(),
        visibility,
        media_count: media_inputs.len() as i16,
        like_count: 0,
        comment_count: 0,
        created_at: now,
        updated_at: now,
        deleted_at: None,
    };
    let media: Vec<MomentMedia> = media_inputs
        .iter()
        .enumerate()
        .map(|(idx, input)| MomentMedia {
            id: Uuid::new_v4(),
            moment_id,
            attachment_id: input.attachment_id,
            position: idx as i16,
            width: input.width,
            height: input.height,
            created_at: now,
        })
        .collect();
    let mut friend_ids = friend_ids(state, caller.id, now).await;
    friend_ids.push(caller.id);
    let author_summary = crate::services::user_summary(state, caller).await?;
    let media_views: Vec<MomentMediaView> = media_inputs
        .iter()
        .enumerate()
        .map(|(idx, input)| {
            let signed = map
                .get(&input.attachment_id)
                .map(|a| sign_attachment(state, a))
                .unwrap_or((None, None));
            MomentMediaView {
                attachment_id: input.attachment_id,
                position: idx as i16,
                url: signed.0,
                url_expires_at: signed.1,
                width: input.width,
                height: input.height,
            }
        })
        .collect();
    let view = MomentView {
        id: moment_id,
        author: author_summary,
        content,
        visibility,
        media: media_views,
        like_count: 0,
        comment_count: 0,
        liked_by_me: false,
        is_mine: true,
        created_at: now,
        updated_at: now,
    };
    let payload = serde_json::json!({"moment": view});
    let bundle = crate::repos::NewMomentBundle {
        moment: moment.clone(),
        media,
        sync_events: vec![make_sync_event(
            friend_ids.clone(),
            "moment.new",
            "moment",
            Some(moment_id),
            None,
            payload.clone(),
        )],
    };
    let saved = state.repos.moments.create_bundle(bundle).await?;
    publish_realtime(state, &friend_ids, "moment.new", payload, now).await;
    let mut views = build_moment_views(state, caller.id, std::slice::from_ref(&saved)).await?;
    views
        .pop()
        .ok_or_else(|| AppError::internal(anyhow::anyhow!("moment view missing")))
}

fn parse_cursor(cursor: Option<&str>) -> AppResult<Option<(DateTime<Utc>, Uuid)>> {
    match cursor.map(str::trim).filter(|c| !c.is_empty()) {
        None => Ok(None),
        Some(raw) => Ok(Some(decode_moment_cursor(raw)?)),
    }
}

pub async fn feed(
    state: &AppState,
    caller: &User,
    query: FeedQuery,
) -> AppResult<MomentListResponse> {
    let limit = crate::validation::normalize_limit(query.limit, 20, 200)?;
    let cursor = parse_cursor(query.cursor.as_deref())?;
    let friends = friend_ids(state, caller.id, Utc::now()).await;
    let mut rows = state
        .repos
        .moments
        .list_feed(caller.id, &friends, cursor, limit + 1)
        .await?;
    let has_more = rows.len() as i64 > limit;
    if has_more {
        rows.pop();
    }
    let next_cursor = rows
        .last()
        .map(|m| encode_moment_cursor(m.created_at, m.id));
    let items = build_moment_views(state, caller.id, &rows).await?;
    Ok(MomentListResponse {
        items,
        next_cursor: if has_more { next_cursor } else { None },
        has_more,
    })
}

pub async fn user_moments(
    state: &AppState,
    caller: &User,
    author_id: Uuid,
    query: FeedQuery,
) -> AppResult<MomentListResponse> {
    let user = state
        .repos
        .users
        .find_user(author_id)
        .await?
        .filter(|u| u.deleted_at.is_none())
        .ok_or_else(AppError::not_found)?;
    let limit = crate::validation::normalize_limit(query.limit, 20, 200)?;
    let cursor = parse_cursor(query.cursor.as_deref())?;
    let friends = is_friend(state, caller.id, user.id).await;
    let mut rows = state
        .repos
        .moments
        .list_user_moments(user.id, caller.id, friends, cursor, limit + 1)
        .await?;
    let has_more = rows.len() as i64 > limit;
    if has_more {
        rows.pop();
    }
    let next_cursor = rows
        .last()
        .map(|m| encode_moment_cursor(m.created_at, m.id));
    let items = build_moment_views(state, caller.id, &rows).await?;
    Ok(MomentListResponse {
        items,
        next_cursor: if has_more { next_cursor } else { None },
        has_more,
    })
}

pub async fn detail(state: &AppState, caller: &User, moment_id: Uuid) -> AppResult<MomentView> {
    let moment = load_visible_moment(state, caller.id, moment_id).await?;
    let mut views = build_moment_views(state, caller.id, std::slice::from_ref(&moment)).await?;
    views
        .pop()
        .ok_or_else(|| AppError::internal(anyhow::anyhow!("moment view missing")))
}

pub async fn delete_moment(state: &AppState, caller: &User, moment_id: Uuid) -> AppResult<()> {
    let moment = state
        .repos
        .moments
        .find_moment(moment_id)
        .await?
        .ok_or_else(AppError::not_found)?;
    if moment.author_id != caller.id {
        return Err(AppError::forbidden("forbidden", "只有作者可以删除动态"));
    }
    let now = Utc::now();
    state
        .repos
        .moments
        .soft_delete_moment(moment.id, now)
        .await?
        .ok_or_else(AppError::not_found)?;
    let mut recipients = friend_ids(state, caller.id, now).await;
    recipients.push(caller.id);
    let payload = serde_json::json!({"moment_id": moment.id, "deleted_at": now});
    state
        .repos
        .sync
        .append_events(
            &[make_sync_event(
                recipients.clone(),
                "moment.deleted",
                "moment",
                Some(moment.id),
                None,
                payload.clone(),
            )],
            now,
        )
        .await?;
    publish_realtime(state, &recipients, "moment.deleted", payload, now).await;
    Ok(())
}

pub async fn like(
    state: &AppState,
    caller: &User,
    moment_id: Uuid,
) -> AppResult<MomentLikeResponse> {
    let moment = load_visible_moment(state, caller.id, moment_id).await?;
    let now = Utc::now();
    state.repos.moments.like(moment.id, caller.id, now).await?;
    let refreshed = state
        .repos
        .moments
        .find_moment(moment.id)
        .await?
        .ok_or_else(AppError::not_found)?;
    let mut recipients = friend_ids(state, moment.author_id, now).await;
    recipients.push(moment.author_id);
    let payload = serde_json::json!({"moment_id": moment.id, "user_id": caller.id, "like_count": refreshed.like_count});
    state
        .repos
        .sync
        .append_events(
            &[make_sync_event(
                recipients.clone(),
                "moment.liked",
                "moment",
                Some(moment.id),
                None,
                payload.clone(),
            )],
            now,
        )
        .await?;
    publish_realtime(state, &recipients, "moment.liked", payload, now).await;
    Ok(MomentLikeResponse {
        moment_id: moment.id,
        liked_by_me: true,
        like_count: refreshed.like_count,
    })
}

pub async fn unlike(
    state: &AppState,
    caller: &User,
    moment_id: Uuid,
) -> AppResult<MomentLikeResponse> {
    let moment = load_visible_moment(state, caller.id, moment_id).await?;
    let now = Utc::now();
    state.repos.moments.unlike(moment.id, caller.id).await?;
    let refreshed = state
        .repos
        .moments
        .find_moment(moment.id)
        .await?
        .ok_or_else(AppError::not_found)?;
    let mut recipients = friend_ids(state, moment.author_id, now).await;
    recipients.push(moment.author_id);
    let payload = serde_json::json!({"moment_id": moment.id, "user_id": caller.id, "like_count": refreshed.like_count});
    state
        .repos
        .sync
        .append_events(
            &[make_sync_event(
                recipients.clone(),
                "moment.unliked",
                "moment",
                Some(moment.id),
                None,
                payload.clone(),
            )],
            now,
        )
        .await?;
    publish_realtime(state, &recipients, "moment.unliked", payload, now).await;
    Ok(MomentLikeResponse {
        moment_id: moment.id,
        liked_by_me: false,
        like_count: refreshed.like_count,
    })
}

pub async fn list_likes(
    state: &AppState,
    caller: &User,
    moment_id: Uuid,
    query: ListQuery,
) -> AppResult<UserListResponse> {
    let moment = load_visible_moment(state, caller.id, moment_id).await?;
    let limit = crate::validation::normalize_limit(query.limit, 50, 100)?;
    let offset = decode_offset(query.cursor.as_deref())?;
    let (users, has_more) = state
        .repos
        .moments
        .list_likers(moment.id, limit, offset)
        .await?;
    let mut items = Vec::with_capacity(users.len());
    for user in &users {
        let (relationship, _) =
            crate::services::relationship_with(state, caller.id, user.id).await?;
        items.push(crate::services::user::build_user_view(state, user, relationship).await?);
    }
    Ok(UserListResponse {
        items,
        next_cursor: if has_more {
            Some(encode_offset(offset + limit))
        } else {
            None
        },
        has_more,
    })
}

async fn build_comment_views(
    state: &AppState,
    comments: &[MomentComment],
) -> AppResult<Vec<MomentCommentView>> {
    if comments.is_empty() {
        return Ok(Vec::new());
    }
    let author_ids: Vec<Uuid> = comments.iter().map(|c| c.author_id).collect();
    let mut unique = author_ids;
    unique.sort();
    unique.dedup();
    let users = state.repos.users.find_users_by_ids(&unique).await?;
    let summaries = user_summaries(state, &users).await?;
    let mut views = Vec::with_capacity(comments.len());
    for c in comments {
        let author = summaries
            .get(&c.author_id)
            .cloned()
            .ok_or_else(|| AppError::internal(anyhow::anyhow!("comment author missing")))?;
        let deleted = c.deleted_at.is_some();
        views.push(MomentCommentView {
            id: c.id,
            moment_id: c.moment_id,
            author,
            content: if deleted {
                None
            } else {
                Some(c.content.clone())
            },
            reply_to_comment_id: c.reply_to_comment_id,
            deleted,
            created_at: c.created_at,
            deleted_at: c.deleted_at,
        });
    }
    Ok(views)
}

pub async fn create_comment(
    state: &AppState,
    caller: &User,
    moment_id: Uuid,
    req: CreateCommentRequest,
) -> AppResult<MomentCommentView> {
    let moment = load_visible_moment(state, caller.id, moment_id).await?;
    let content = validate_text("content", &req.content, 500)?;
    let content = content.trim().to_string();
    if let Some(reply_id) = req.reply_to_comment_id {
        let target = state.repos.moments.find_comment(reply_id).await?;
        match target {
            Some(c) if c.moment_id == moment.id && c.deleted_at.is_none() => {}
            _ => {
                return Err(AppError::validation(
                    "reply_to_comment_id",
                    "回复的评论不存在或已删除",
                ))
            }
        }
    }
    let now = Utc::now();
    let comment = MomentComment {
        id: Uuid::new_v4(),
        moment_id: moment.id,
        author_id: caller.id,
        reply_to_comment_id: req.reply_to_comment_id,
        content: content.clone(),
        created_at: now,
        deleted_at: None,
    };
    let saved = state.repos.moments.create_comment(comment).await?;
    let refreshed = state
        .repos
        .moments
        .find_moment(moment.id)
        .await?
        .ok_or_else(AppError::not_found)?;
    let mut views = build_comment_views(state, std::slice::from_ref(&saved)).await?;
    let view = views
        .pop()
        .ok_or_else(|| AppError::internal(anyhow::anyhow!("comment view missing")))?;
    let mut recipients = friend_ids(state, moment.author_id, now).await;
    recipients.push(moment.author_id);
    recipients.push(caller.id);
    recipients.sort();
    recipients.dedup();
    let payload = serde_json::json!({"moment_id": moment.id, "comment": view, "comment_count": refreshed.comment_count});
    state
        .repos
        .sync
        .append_events(
            &[make_sync_event(
                recipients.clone(),
                "moment.comment.created",
                "comment",
                Some(saved.id),
                None,
                payload.clone(),
            )],
            now,
        )
        .await?;
    publish_realtime(state, &recipients, "moment.comment.created", payload, now).await;
    Ok(view)
}

pub async fn list_comments(
    state: &AppState,
    caller: &User,
    moment_id: Uuid,
    query: ListQuery,
) -> AppResult<MomentCommentListResponse> {
    let moment = load_visible_moment(state, caller.id, moment_id).await?;
    let limit = crate::validation::normalize_limit(query.limit, 100, 500)?;
    let offset = decode_offset(query.cursor.as_deref())?;
    let comments = state
        .repos
        .moments
        .list_comments(moment.id, limit + 1, offset)
        .await?;
    let has_more = comments.len() as i64 > limit;
    let page: Vec<MomentComment> = comments.into_iter().take(limit as usize).collect();
    let items = build_comment_views(state, &page).await?;
    Ok(MomentCommentListResponse {
        items,
        next_cursor: if has_more {
            Some(encode_offset(offset + limit))
        } else {
            None
        },
        has_more,
    })
}

pub async fn delete_comment(
    state: &AppState,
    caller: &User,
    moment_id: Uuid,
    comment_id: Uuid,
) -> AppResult<()> {
    let moment = state
        .repos
        .moments
        .find_moment(moment_id)
        .await?
        .ok_or_else(AppError::not_found)?;
    let Some(comment) = state
        .repos
        .moments
        .find_comment(comment_id)
        .await?
        .filter(|c| c.moment_id == moment.id && c.deleted_at.is_none())
    else {
        return Err(AppError::not_found());
    };
    if comment.author_id != caller.id && moment.author_id != caller.id {
        return Err(AppError::forbidden(
            "forbidden",
            "只有评论作者或动态作者可以删除评论",
        ));
    }
    let now = Utc::now();
    state
        .repos
        .moments
        .soft_delete_comment(moment.id, comment.id, now)
        .await?
        .ok_or_else(AppError::not_found)?;
    let refreshed = state
        .repos
        .moments
        .find_moment(moment.id)
        .await?
        .ok_or_else(AppError::not_found)?;
    let mut recipients = friend_ids(state, moment.author_id, now).await;
    recipients.push(moment.author_id);
    recipients.push(comment.author_id);
    recipients.sort();
    recipients.dedup();
    let payload = serde_json::json!({"moment_id": moment.id, "comment_id": comment.id, "comment_count": refreshed.comment_count});
    state
        .repos
        .sync
        .append_events(
            &[make_sync_event(
                recipients.clone(),
                "moment.comment.deleted",
                "comment",
                Some(comment.id),
                None,
                payload.clone(),
            )],
            now,
        )
        .await?;
    publish_realtime(state, &recipients, "moment.comment.deleted", payload, now).await;
    Ok(())
}

#[allow(dead_code)]
fn _unused(_: Relationship, _: UserSummary) {}
