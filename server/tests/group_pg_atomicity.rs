//! Real-PostgreSQL atomicity tests for owner transfer and the new group SQL.
//! Runs only when `TEST_DATABASE_URL` is set (skipped otherwise) so the
//! in-memory test suite stays Docker-free.

use chrono::Utc;
use serde_json::json;
use uuid::Uuid;
use zakchat_server::models::conversation::{Conversation, ConversationType};
use zakchat_server::models::group::{
    Group, GroupJoinMode, GroupJoinRequest, GroupJoinRequestStatus, GroupMember, GroupRole,
};
use zakchat_server::models::message::{Message, MessageContentType, MessageSource};
use zakchat_server::models::user::User;
use zakchat_server::repos::{GroupBundle, Repos};

fn synthetic_user(zak_id: &str, display_name: &str) -> User {
    let now = Utc::now();
    User {
        id: Uuid::new_v4(),
        zak_id: zak_id.to_string(),
        username: Some(zak_id.to_string()),
        email: None,
        password_hash: Some("$argon2id$synthetic-test-hash".to_string()),
        display_name: display_name.to_string(),
        avatar_attachment_id: None,
        avatar_url: None,
        bio: String::new(),
        is_virtual: false,
        owner_id: None,
        is_elite: false,
        token_version: 0,
        last_active_at: Some(now),
        created_at: now,
        updated_at: now,
        deleted_at: None,
    }
}

fn group_no() -> String {
    let n = Uuid::new_v4().as_u128() % 100_000_000;
    format!("9{n:08}")
}

async fn create_bundle_group(
    repos: &Repos,
    owner: &User,
    members: &[&User],
    name: &str,
    join_mode: GroupJoinMode,
    searchable: bool,
) -> Group {
    let now = Utc::now();
    let group = Group {
        id: Uuid::new_v4(),
        name: name.to_string(),
        avatar_attachment_id: None,
        owner_id: owner.id,
        announcement: String::new(),
        announcement_updated_at: None,
        max_members: 500,
        member_count: (members.len() + 1) as i32,
        group_no: group_no(),
        join_mode,
        searchable,
        welcome: String::new(),
        mute_all: false,
        mute_all_until: None,
        created_at: now,
        updated_at: now,
        deleted_at: None,
    };
    let conversation_id = Uuid::new_v4();
    let message_id = Uuid::new_v4();
    let mut group_members = vec![GroupMember {
        group_id: group.id,
        user_id: owner.id,
        role: GroupRole::Owner,
        group_nickname: None,
        invited_by: None,
        joined_at: now,
        left_at: None,
        muted_until: None,
        updated_at: now,
    }];
    for m in members {
        group_members.push(GroupMember {
            group_id: group.id,
            user_id: m.id,
            role: GroupRole::Member,
            group_nickname: None,
            invited_by: Some(owner.id),
            joined_at: now,
            left_at: None,
            muted_until: None,
            updated_at: now,
        });
    }
    let conversation = Conversation {
        id: conversation_id,
        conversation_type: ConversationType::Group,
        group_id: Some(group.id),
        direct_key: None,
        last_seq: 1,
        last_message_id: Some(message_id),
        last_message_at: Some(now),
        created_at: now,
        updated_at: now,
    };
    let system_message = Message {
        id: message_id,
        conversation_id,
        group_id: Some(group.id),
        seq: 1,
        client_msg_id: Uuid::new_v4(),
        sender_id: None,
        source: MessageSource::System,
        actor_id: None,
        content_type: MessageContentType::System,
        content: Some("created".to_string()),
        reply_to_message_id: None,
        mention_user_ids: vec![],
        mention_all: false,
        meta: json!({"event": "group_created"}),
        edited_at: None,
        deleted_at: None,
        delete_kind: None,
        deleted_by: None,
        created_at: now,
    };
    let _unused: Option<()> = None;
    repos
        .groups
        .create_group_bundle(GroupBundle {
            group: group.clone(),
            conversation,
            members: group_members,
            system_message,
            sync_events: vec![],
        })
        .await
        .expect("create group bundle")
}

async fn cleanup_group(pool: &sqlx::PgPool, group_id: Uuid, user_ids: &[Uuid]) {
    let _ = sqlx::query("DELETE FROM group_announcement_acks WHERE announcement_id IN (SELECT id FROM group_announcements WHERE group_id=$1)")
        .bind(group_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM group_announcements WHERE group_id=$1")
        .bind(group_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM group_join_requests WHERE group_id=$1")
        .bind(group_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM messages WHERE group_id=$1")
        .bind(group_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM conversation_members WHERE conversation_id IN (SELECT id FROM conversations WHERE group_id=$1)")
        .bind(group_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM conversations WHERE group_id=$1")
        .bind(group_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM group_members WHERE group_id=$1")
        .bind(group_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM groups WHERE id=$1")
        .bind(group_id)
        .execute(pool)
        .await;
    for uid in user_ids {
        let _ = sqlx::query("DELETE FROM sync_events WHERE user_id=$1")
            .bind(uid)
            .execute(pool)
            .await;
        let _ = sqlx::query("DELETE FROM users WHERE id=$1")
            .bind(uid)
            .execute(pool)
            .await;
    }
}

async fn test_pool() -> Option<sqlx::PgPool> {
    let Ok(url) = std::env::var("TEST_DATABASE_URL") else {
        eprintln!("skipping PG test: TEST_DATABASE_URL not set");
        return None;
    };
    let pool = sqlx::PgPool::connect(&url)
        .await
        .expect("connect TEST_DATABASE_URL");
    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .expect("run migrations");
    Some(pool)
}

#[tokio::test]
async fn pg_owner_transfer_is_atomic_rolls_back_and_survives_races() {
    let Some(pool) = test_pool().await else {
        return;
    };
    let repos = Repos::postgres(pool.clone());
    let suffix = &Uuid::new_v4().simple().to_string()[..10];
    let owner = repos
        .users
        .create_user(synthetic_user(&format!("pg_o_{suffix}"), "PG Owner"))
        .await
        .unwrap();
    let target = repos
        .users
        .create_user(synthetic_user(&format!("pg_t_{suffix}"), "PG Target"))
        .await
        .unwrap();
    let other = repos
        .users
        .create_user(synthetic_user(&format!("pg_x_{suffix}"), "PG Other"))
        .await
        .unwrap();
    let group = create_bundle_group(
        &repos,
        &owner,
        &[&target, &other],
        "PG Atomic",
        GroupJoinMode::InviteOnly,
        false,
    )
    .await;
    let now = Utc::now();

    // Previously the target was promoted before the old owner was downgraded,
    // violating `group_members_one_owner_idx`. Must succeed atomically now.
    let updated = repos
        .groups
        .transfer_group_owner(group.id, target.id, owner.id, GroupRole::Admin, now)
        .await
        .expect("transfer query")
        .expect("target promoted");
    assert_eq!(updated.user_id, target.id);
    assert_eq!(updated.role, GroupRole::Owner);
    let group_after = repos.groups.find_group(group.id).await.unwrap().unwrap();
    assert_eq!(group_after.owner_id, target.id);
    assert_eq!(
        repos
            .groups
            .find_member(group.id, owner.id)
            .await
            .unwrap()
            .unwrap()
            .role,
        GroupRole::Admin
    );
    let owner_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM group_members WHERE group_id=$1 AND role='owner' AND left_at IS NULL",
    )
    .bind(group.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(owner_count, 1);
    let conv_roles: Vec<(String, String)> = sqlx::query_as(
        "SELECT cm.user_id::text, cm.role::text FROM conversation_members cm JOIN conversations c ON c.id=cm.conversation_id WHERE c.group_id=$1 ORDER BY cm.user_id",
    )
    .bind(group.id)
    .fetch_all(&pool)
    .await
    .unwrap();
    let role_for = |uid: Uuid| {
        conv_roles
            .iter()
            .find(|(id, _)| id == &uid.to_string())
            .map(|(_, r)| r.clone())
            .unwrap()
    };
    assert_eq!(role_for(target.id), "owner");
    assert_eq!(role_for(owner.id), "admin");
    assert_eq!(role_for(other.id), "member");

    // Rollback: target is currently owner; transferring to a missing user must
    // fail and roll back the downgrade of the previous owner (target).
    let missing = Uuid::new_v4();
    let rollback = repos
        .groups
        .transfer_group_owner(group.id, missing, target.id, GroupRole::Admin, now)
        .await
        .expect("rollback query");
    assert!(rollback.is_none());
    assert_eq!(
        repos
            .groups
            .find_member(group.id, target.id)
            .await
            .unwrap()
            .unwrap()
            .role,
        GroupRole::Owner,
        "previous owner must stay owner after failed transfer"
    );
    assert_eq!(
        repos
            .groups
            .find_group(group.id)
            .await
            .unwrap()
            .unwrap()
            .owner_id,
        target.id
    );

    // Stale precondition (wrong previous owner id) → None, no mutation.
    let stale = repos
        .groups
        .transfer_group_owner(group.id, other.id, owner.id, GroupRole::Admin, now)
        .await
        .unwrap();
    assert!(stale.is_none());
    assert_eq!(
        repos
            .groups
            .find_member(group.id, other.id)
            .await
            .unwrap()
            .unwrap()
            .role,
        GroupRole::Member
    );

    // Concurrent transfers: row lock serializes them; exactly one succeeds and
    // the group still has exactly one active owner.
    let (r1, r2) = tokio::join!(
        repos
            .groups
            .transfer_group_owner(group.id, other.id, target.id, GroupRole::Admin, now),
        repos
            .groups
            .transfer_group_owner(group.id, owner.id, target.id, GroupRole::Admin, now),
    );
    let ok_count = [&r1, &r2]
        .iter()
        .filter(|r| matches!(r, Ok(Some(_))))
        .count();
    assert_eq!(ok_count, 1, "exactly one concurrent transfer wins");
    let final_group = repos.groups.find_group(group.id).await.unwrap().unwrap();
    let final_owner_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM group_members WHERE group_id=$1 AND role='owner' AND left_at IS NULL",
    )
    .bind(group.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(final_owner_count, 1);
    let final_owner_role = repos
        .groups
        .find_member(group.id, final_group.owner_id)
        .await
        .unwrap()
        .unwrap()
        .role;
    assert_eq!(final_owner_role, GroupRole::Owner);

    cleanup_group(&pool, group.id, &[owner.id, target.id, other.id]).await;
}

#[tokio::test]
async fn pg_announcements_join_requests_and_search_roundtrip() {
    let Some(pool) = test_pool().await else {
        return;
    };
    let repos = Repos::postgres(pool.clone());
    let suffix = &Uuid::new_v4().simple().to_string()[..10];
    let owner = repos
        .users
        .create_user(synthetic_user(&format!("pg_a_{suffix}"), "PG Ann Owner"))
        .await
        .unwrap();
    let applicant = repos
        .users
        .create_user(synthetic_user(&format!("pg_b_{suffix}"), "PG Applicant"))
        .await
        .unwrap();
    let group = create_bundle_group(
        &repos,
        &owner,
        &[],
        &format!("PG Searchable {suffix}"),
        GroupJoinMode::Approval,
        true,
    )
    .await;
    let now = Utc::now();

    // Search by exact group_no and name substring finds the searchable group.
    let by_no = repos
        .groups
        .find_group_by_no(&group.group_no)
        .await
        .unwrap()
        .expect("find by group_no");
    assert_eq!(by_no.id, group.id);
    let (found, _) = repos
        .groups
        .search_groups(&format!("searchable {suffix}"), 10, 0)
        .await
        .unwrap();
    assert!(found.iter().any(|g| g.id == group.id));
    let (hidden, _) = repos
        .groups
        .search_groups("definitely-not-a-group-name-xyz", 10, 0)
        .await
        .unwrap();
    assert!(hidden.is_empty());

    // Announcements: versions increment, publisher auto-acked, acks idempotent.
    let a1 = repos
        .groups
        .publish_announcement(group.id, Some(owner.id), "v1 notice".into(), now)
        .await
        .unwrap();
    assert_eq!(a1.version, 1);
    let a2 = repos
        .groups
        .publish_announcement(group.id, Some(owner.id), "v2 notice".into(), now)
        .await
        .unwrap();
    assert_eq!(a2.version, 2);
    let latest = repos
        .groups
        .latest_announcement(group.id)
        .await
        .unwrap()
        .expect("latest announcement");
    assert_eq!(latest.id, a2.id);
    let (all, more) = repos
        .groups
        .list_announcements(group.id, 10, 0)
        .await
        .unwrap();
    assert_eq!(all.len(), 2);
    assert!(!more);
    assert_eq!(all[0].id, a2.id);
    let first_ack = repos
        .groups
        .ack_announcement(a2.id, applicant.id, now)
        .await
        .unwrap();
    let second_ack = repos
        .groups
        .ack_announcement(a2.id, applicant.id, now + chrono::Duration::seconds(5))
        .await
        .unwrap();
    assert_eq!(first_ack, second_ack, "ack is idempotent");
    assert_eq!(
        repos.groups.count_announcement_acks(a2.id).await.unwrap(),
        2,
        "publisher + applicant"
    );
    let (status_rows, _) = repos
        .groups
        .list_announcement_ack_status(group.id, a2.id, 10, 0)
        .await
        .unwrap();
    assert_eq!(status_rows.len(), 1, "only active member is listed");
    assert!(
        status_rows[0].1.is_some(),
        "owner is the publisher and auto-acked"
    );

    // Join requests: pending unique per (group,user), status filter/update.
    let req = GroupJoinRequest {
        id: Uuid::new_v4(),
        group_id: group.id,
        user_id: applicant.id,
        status: GroupJoinRequestStatus::Pending,
        message: Some("please".into()),
        created_at: now,
        updated_at: now,
        reviewed_at: None,
        reviewed_by: None,
    };
    let saved = repos.groups.create_join_request(req.clone()).await.unwrap();
    assert_eq!(saved.status, GroupJoinRequestStatus::Pending);
    let dup = repos.groups.create_join_request(req).await;
    assert!(dup.is_err(), "second pending request must conflict");
    let pending = repos
        .groups
        .find_pending_join_request(group.id, applicant.id)
        .await
        .unwrap()
        .expect("pending request");
    assert_eq!(pending.id, saved.id);
    let (pending_list, _) = repos
        .groups
        .list_join_requests(group.id, Some(GroupJoinRequestStatus::Pending), 10, 0)
        .await
        .unwrap();
    assert_eq!(pending_list.len(), 1);
    let (approved_list, _) = repos
        .groups
        .list_join_requests(group.id, Some(GroupJoinRequestStatus::Approved), 10, 0)
        .await
        .unwrap();
    assert!(approved_list.is_empty());
    let mut decided = saved;
    decided.status = GroupJoinRequestStatus::Approved;
    decided.updated_at = now;
    decided.reviewed_at = Some(now);
    decided.reviewed_by = Some(owner.id);
    let decided = repos
        .groups
        .update_join_request(decided)
        .await
        .unwrap()
        .expect("updated request");
    assert_eq!(decided.status, GroupJoinRequestStatus::Approved);
    assert_eq!(decided.reviewed_by, Some(owner.id));
    let (all_requests, _) = repos
        .groups
        .list_join_requests(group.id, None, 10, 0)
        .await
        .unwrap();
    assert_eq!(all_requests.len(), 1);

    cleanup_group(&pool, group.id, &[owner.id, applicant.id]).await;
}
