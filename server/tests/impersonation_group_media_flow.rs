//! Group-chat impersonation: creator sends text/image/file as the virtual
//! contact; members see and can download the attachments; creator must be in
//! the group; only the creator may impersonate.

mod common;

use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use common::*;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

use zakchat_server::config::Config;
use zakchat_server::services::reply::StubReplyEngine;

const MEDIA_BYTES: &[u8] = b"group-media-bytes";

async fn spawn_mock_s3() -> String {
    let app = axum::Router::new().fallback(move || async move {
        (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/octet-stream")],
            MEDIA_BYTES.to_vec(),
        )
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind mock s3");
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    format!("http://{addr}")
}

async fn raw_get(app: &TestApp, uri: &str, token: Option<&str>) -> (StatusCode, Vec<u8>) {
    let mut builder = Request::builder().method("GET").uri(uri);
    if let Some(token) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let resp = app
        .router
        .clone()
        .oneshot(builder.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    let bytes = resp
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec();
    (status, bytes)
}

fn media_path(url: &str) -> String {
    let path = url
        .strip_prefix("http://localhost:8080")
        .expect("stable media URL origin");
    path.split('?').next().unwrap().to_string()
}

#[tokio::test]
async fn group_impersonation_text_image_file_permissions_and_downloads() {
    let mock_s3 = spawn_mock_s3().await;
    let mut config = Config::for_tests();
    config.s3.endpoint = mock_s3.clone();
    config.s3.internal_endpoint = Some(mock_s3);
    let app = build_test_app_with(config, Arc::new(StubReplyEngine), None, None).await;
    let owner = user(&app, "grp_owner", "Owner").await;
    let friend = user(&app, "grp_friend", "Friend").await;
    let stranger = user(&app, "grp_stranger", "Stranger").await;
    let contact_id = create_virtual(&app, &owner, "Mochi").await;
    add_virtual_friend(&app, &owner, &friend, &contact_id).await;

    // Group contains creator, friend and the virtual contact.
    let group = app
        .post(
            "/api/v1/groups",
            Some(&owner.token),
            Some(json!({"name": "Salon", "member_ids": [friend.id, contact_id]})),
        )
        .await;
    assert_eq!(group.status, StatusCode::CREATED, "{}", group.body);
    let group_id = group.body["id"].as_str().unwrap().to_string();
    let group_conv = group.body["conversation_id"].as_str().unwrap().to_string();
    let base = format!("/api/v1/virtual-contacts/{contact_id}");

    // 1) Text in group.
    let imp_text = app
        .post(
            &format!("{base}/impersonate"),
            Some(&owner.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "conversation_id": group_conv,
                "content_type": "text",
                "content": "群里好呀"
            })),
        )
        .await;
    assert_eq!(imp_text.status, StatusCode::CREATED, "{}", imp_text.body);
    assert_eq!(imp_text.body["sender_id"], contact_id);
    assert_eq!(imp_text.body["source"], "impersonation");
    assert_eq!(imp_text.body["actor_id"], owner.id);
    assert_eq!(imp_text.body["group_id"], group_id);
    assert_eq!(imp_text.body["meta"]["impersonated_by"], owner.id);

    // 2) Image in group using the creator's uploaded chat_image attachment.
    let img = upload_ready(&app, &owner.token, "chat_image", "mochi.png", "image/png").await;
    let imp_img = app
        .post(
            &format!("{base}/impersonate"),
            Some(&owner.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "conversation_id": group_conv,
                "content_type": "image",
                "content": "群里的图片",
                "attachment_ids": [img]
            })),
        )
        .await;
    assert_eq!(imp_img.status, StatusCode::CREATED, "{}", imp_img.body);
    assert_eq!(imp_img.body["content_type"], "image");
    assert_eq!(imp_img.body["sender_id"], contact_id);
    assert_eq!(imp_img.body["source"], "impersonation");
    assert_eq!(imp_img.body["group_id"], group_id);
    assert_eq!(imp_img.body["attachments"][0]["id"], img);
    assert_eq!(imp_img.body["attachments"][0]["purpose"], "chat_image");
    assert_eq!(imp_img.body["attachments"][0]["filename"], "mochi.png");
    let img_url = imp_img.body["attachments"][0]["url"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(img_url.contains("/api/v1/media/"));
    assert!(img_url.contains("/content?token="));

    // 3) File in group.
    let file = upload_ready(&app, &owner.token, "chat_file", "note.txt", "text/plain").await;
    let imp_file = app
        .post(
            &format!("{base}/impersonate"),
            Some(&owner.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "conversation_id": group_conv,
                "content_type": "file",
                "attachment_ids": [file]
            })),
        )
        .await;
    assert_eq!(imp_file.status, StatusCode::CREATED, "{}", imp_file.body);
    assert_eq!(imp_file.body["content_type"], "file");
    assert_eq!(imp_file.body["sender_id"], contact_id);
    assert_eq!(imp_file.body["source"], "impersonation");
    assert_eq!(imp_file.body["group_id"], group_id);
    assert_eq!(imp_file.body["attachments"][0]["id"], file);
    assert_eq!(imp_file.body["attachments"][0]["purpose"], "chat_file");
    let file_url = imp_file.body["attachments"][0]["url"]
        .as_str()
        .unwrap()
        .to_string();

    // Group member sees all three as messages from the virtual contact; a
    // non-member cannot read the conversation.
    let history = app
        .get(
            &format!("/api/v1/conversations/{group_conv}/messages"),
            Some(&friend.token),
        )
        .await;
    assert_eq!(history.status, StatusCode::OK, "{}", history.body);
    let items: Vec<Value> = history
        .arr("items")
        .iter()
        .filter(|m| m["source"] != "system")
        .cloned()
        .collect();
    assert_eq!(items.len(), 3, "{}", history.body);
    for item in &items {
        assert_eq!(item["sender_id"], contact_id);
        assert_eq!(item["source"], "impersonation");
        assert_eq!(item["group_id"], group_id);
        assert_eq!(item["actor_id"], owner.id);
    }
    let img_msg = items
        .iter()
        .find(|m| m["content_type"] == "image")
        .expect("image message");
    assert_eq!(img_msg["attachments"][0]["id"], img);
    let file_msg = items
        .iter()
        .find(|m| m["content_type"] == "file")
        .expect("file message");
    assert_eq!(file_msg["attachments"][0]["id"], file);
    let outsider = app
        .get(
            &format!("/api/v1/conversations/{group_conv}/messages"),
            Some(&stranger.token),
        )
        .await;
    assert_error(&outsider, StatusCode::FORBIDDEN, "not_in_conversation");

    // Group members can download both attachments (stable URL without token
    // requires Bearer + conversation membership); outsiders get 403.
    let (status, bytes) = raw_get(&app, &media_path(&img_url), Some(&friend.token)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes, MEDIA_BYTES);
    let (status, bytes) = raw_get(&app, &media_path(&file_url), Some(&friend.token)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes, MEDIA_BYTES);
    let (status, _) = raw_get(&app, &media_path(&img_url), Some(&stranger.token)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = raw_get(&app, &media_path(&img_url), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Non-owner cannot impersonate in the group.
    assert_error(
        &app.post(
            &format!("{base}/impersonate"),
            Some(&friend.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "conversation_id": group_conv,
                "content_type": "text",
                "content": "me?"
            })),
        )
        .await,
        StatusCode::FORBIDDEN,
        "not_virtual_owner",
    );

    // Creator must also be an active group member. Friend creates a group with
    // owner + virtual contact, then removes the owner (creator) from the group.
    let group2 = app
        .post(
            "/api/v1/groups",
            Some(&friend.token),
            Some(json!({"name": "Other", "member_ids": [owner.id, contact_id]})),
        )
        .await;
    assert_eq!(group2.status, StatusCode::CREATED, "{}", group2.body);
    let group2_id = group2.body["id"].as_str().unwrap().to_string();
    let group2_conv = group2.body["conversation_id"].as_str().unwrap().to_string();
    let removed = app
        .delete(
            &format!("/api/v1/groups/{group2_id}/members/{}", owner.id),
            Some(&friend.token),
        )
        .await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT, "{}", removed.body);
    assert_error(
        &app.post(
            &format!("{base}/impersonate"),
            Some(&owner.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "conversation_id": group2_conv,
                "content_type": "text",
                "content": "still owner?"
            })),
        )
        .await,
        StatusCode::FORBIDDEN,
        "not_in_conversation",
    );

    // Direct POV conversation (creator not a member) still allows impersonation.
    let (pov_conv, _) = start_direct(&app, &friend, &contact_id).await;
    let pov = app
        .post(
            &format!("{base}/impersonate"),
            Some(&owner.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "conversation_id": pov_conv,
                "content_type": "text",
                "content": "私聊也可以"
            })),
        )
        .await;
    assert_eq!(pov.status, StatusCode::CREATED, "{}", pov.body);
    assert_eq!(pov.body["source"], "impersonation");
    assert_eq!(pov.body["sender_id"], contact_id);
    let _: Value = pov.body.clone();
}
