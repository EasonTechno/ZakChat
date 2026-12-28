mod common;

use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, HeaderMap, Request, StatusCode};
use common::*;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;
use zakchat_server::config::Config;
use zakchat_server::services::reply::StubReplyEngine;

const IMAGE_BYTES: &[u8] = b"\x89PNG\r\n\x1a\nzakchat-media-content-probe";
const FILE_BYTES: &[u8] = b"%PDF-1.4 zakchat file probe";

/// Tiny HTTP server emulating MinIO GET responses (no signature verification).
async fn spawn_mock_s3(body: &'static [u8]) -> String {
    let app = axum::Router::new().fallback(move || {
        let body = body.to_vec();
        async move {
            (
                StatusCode::OK,
                [(header::CONTENT_TYPE, "application/octet-stream")],
                body,
            )
        }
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

async fn app_with_mock_s3() -> (TestApp, String) {
    let mock = spawn_mock_s3(IMAGE_BYTES).await;
    let mut config = Config::for_tests();
    config.s3.endpoint = mock.clone();
    config.s3.internal_endpoint = Some(mock.clone());
    let app = build_test_app_with(config, Arc::new(StubReplyEngine), None, None).await;
    (app, mock)
}

async fn raw_get(
    app: &TestApp,
    path: &str,
    token: Option<&str>,
    if_none_match: Option<&str>,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let mut builder = Request::builder().method("GET").uri(path);
    if let Some(token) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    if let Some(inm) = if_none_match {
        builder = builder.header(header::IF_NONE_MATCH, inm);
    }
    let response = app
        .router
        .clone()
        .oneshot(builder.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec();
    (status, headers, bytes)
}

async fn upload_complete(
    app: &TestApp,
    token: &str,
    purpose: &str,
    filename: &str,
    mime: &str,
) -> (String, String) {
    let created = app
        .post(
            "/api/v1/media/uploads",
            Some(token),
            Some(json!({
                "purpose": purpose,
                "filename": filename,
                "mime_type": mime,
                "size_bytes": IMAGE_BYTES.len() as i64
            })),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let id = created.body["attachment_id"].as_str().unwrap().to_string();
    let completed = app
        .post(
            &format!("/api/v1/media/uploads/{id}/complete"),
            Some(token),
            Some(json!({})),
        )
        .await;
    assert_eq!(completed.status, StatusCode::OK, "{}", completed.body);
    let url = completed.body["url"].as_str().unwrap().to_string();
    assert!(completed.body["url_expires_at"].is_null());
    assert!(url.starts_with("http://localhost:8080/api/v1/media/"));
    assert!(url.contains(&format!("/api/v1/media/{id}/content?token=")));
    (id, url)
}

fn path_of(url: &str) -> &str {
    url.strip_prefix("http://localhost:8080")
        .expect("stable URL must use PUBLIC_BASE_URL origin")
}

#[tokio::test]
async fn stable_content_url_serves_after_time_and_enforces_access() {
    let (app, _mock) = app_with_mock_s3().await;
    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;
    let carol = user(&app, "carol_01", "Carol").await;
    befriend(&app, &alice, &bob).await;
    let (conv_id, _) = start_direct(&app, &alice, &bob.id).await;

    // Upload a chat image; complete returns a stable, non-expiring URL.
    let (att_id, att_url) =
        upload_complete(&app, &alice.token, "chat_image", "cat.png", "image/png").await;
    assert_eq!(
        att_url,
        format!(
            "http://localhost:8080/api/v1/media/{att_id}/content?token={}",
            att_url.split("token=").nth(1).unwrap()
        )
    );
    let att_path = path_of(&att_url).to_string();

    // Image loaders (no Authorization header) can use the token URL.
    let (status, headers, bytes) = raw_get(&app, &att_path, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes, IMAGE_BYTES);
    assert_eq!(headers.get(header::CONTENT_TYPE).unwrap(), "image/png");
    assert_eq!(
        headers
            .get(header::CONTENT_LENGTH)
            .unwrap()
            .to_str()
            .unwrap(),
        IMAGE_BYTES.len().to_string()
    );
    let cache = headers
        .get(header::CACHE_CONTROL)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(
        cache.contains("private"),
        "unexpected cache-control: {cache}"
    );
    assert!(
        cache.contains("max-age=604800"),
        "unexpected cache-control: {cache}"
    );
    assert_eq!(headers.get("x-content-type-options").unwrap(), "nosniff");
    let disposition = headers
        .get(header::CONTENT_DISPOSITION)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(
        disposition.starts_with("inline;"),
        "unexpected disposition: {disposition}"
    );
    let etag = headers
        .get(header::ETAG)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(etag.starts_with('"') && etag.ends_with('"'));

    // Conditional request revalidates to 304 without re-streaming bytes.
    let (status, headers_304, bytes_304) = raw_get(&app, &att_path, None, Some(&etag)).await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert!(bytes_304.is_empty());
    assert_eq!(
        headers_304.get(header::ETAG).unwrap().to_str().unwrap(),
        etag
    );

    // Fetching again later (a fresh client / after any amount of time) is still 200.
    let (status, _, bytes_again) = raw_get(&app, &att_path, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes_again, IMAGE_BYTES);

    // URL is stable across DTO renders (metadata + message attachment).
    let meta = app
        .get(&format!("/api/v1/media/{att_id}"), Some(&alice.token))
        .await;
    assert_eq!(meta.body["url"], att_url);
    assert!(meta.body["url_expires_at"].is_null());

    let msg = app
        .post(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&alice.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "content_type": "image",
                "attachment_ids": [att_id]
            })),
        )
        .await;
    assert_eq!(msg.status, StatusCode::CREATED, "{}", msg.body);
    assert_eq!(msg.body["attachments"][0]["url"], att_url);
    let bob_hist = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&bob.token),
        )
        .await;
    assert_eq!(bob_hist.arr("items")[0]["attachments"][0]["url"], att_url);

    // Access control without the token:
    // - conversation member (bob) with Bearer -> 200
    let (status, _, bytes) = raw_get(
        &app,
        &format!("/api/v1/media/{att_id}/content"),
        Some(&bob.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes, IMAGE_BYTES);
    // - uploader (alice) with Bearer -> 200
    let (status, _, _) = raw_get(
        &app,
        &format!("/api/v1/media/{att_id}/content"),
        Some(&alice.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // - authenticated outsider (carol) -> 403 forbidden
    let (status, _, _) = raw_get(
        &app,
        &format!("/api/v1/media/{att_id}/content"),
        Some(&carol.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // - anonymous without token -> 401
    let (status, _, _) =
        raw_get(&app, &format!("/api/v1/media/{att_id}/content"), None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // - tampered token -> 403
    let bad_token = "0".repeat(64);
    let (status, _, _) = raw_get(
        &app,
        &format!("/api/v1/media/{att_id}/content?token={bad_token}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Friend-only moment media: friend can read with Bearer, outsider can't.
    let (m_att, m_url) = upload_complete(
        &app,
        &alice.token,
        "moment_image",
        "moment.png",
        "image/png",
    )
    .await;
    let moment = app
        .post(
            "/api/v1/moments",
            Some(&alice.token),
            Some(json!({
                "content": "look",
                "visibility": "friends",
                "media": [{"attachment_id": m_att}]
            })),
        )
        .await;
    assert_eq!(moment.status, StatusCode::CREATED, "{}", moment.body);
    assert_eq!(moment.body["media"][0]["url"], m_url);
    let feed = app.get("/api/v1/moments/feed", Some(&bob.token)).await;
    assert_eq!(feed.arr("items")[0]["media"][0]["url"], m_url);
    let (status, _, _) = raw_get(
        &app,
        &format!("/api/v1/media/{m_att}/content"),
        Some(&bob.token),
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "friend should read friends-only moment media"
    );
    let (status, _, _) = raw_get(
        &app,
        &format!("/api/v1/media/{m_att}/content"),
        Some(&carol.token),
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "non-friend must not read friends-only moment media"
    );
    let (status, _, bytes) = raw_get(&app, path_of(&m_url), None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes, IMAGE_BYTES);

    // Public moment media: any signed-in user can read.
    let (p_att, _) = upload_complete(
        &app,
        &alice.token,
        "moment_image",
        "public.png",
        "image/png",
    )
    .await;
    let public = app
        .post(
            "/api/v1/moments",
            Some(&alice.token),
            Some(json!({
                "content": "public",
                "visibility": "public",
                "media": [{"attachment_id": p_att}]
            })),
        )
        .await;
    assert_eq!(public.status, StatusCode::CREATED, "{}", public.body);
    let (status, _, _) = raw_get(
        &app,
        &format!("/api/v1/media/{p_att}/content"),
        Some(&carol.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Avatars are readable by any signed-in user (and via the stable URL token).
    let (a_att, a_url) = upload_complete(&app, &alice.token, "avatar", "me.png", "image/png").await;
    let updated = app
        .patch(
            "/api/v1/me",
            Some(&alice.token),
            json!({"avatar_attachment_id": a_att}),
        )
        .await;
    assert_eq!(updated.status, StatusCode::OK, "{}", updated.body);
    assert_eq!(updated.body["avatar_url"], a_url);
    let user_view = app
        .get(&format!("/api/v1/users/{}", alice.id), Some(&carol.token))
        .await;
    assert_eq!(user_view.body["avatar_url"], a_url);
    let (status, headers, _) = raw_get(
        &app,
        &format!("/api/v1/media/{a_att}/content"),
        Some(&carol.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers
        .get(header::CONTENT_DISPOSITION)
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("inline;"));
    // Avatar content is public (image loaders without headers), with public cache headers.
    let (status, headers, bytes) =
        raw_get(&app, &format!("/api/v1/media/{a_att}/content"), None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes, IMAGE_BYTES);
    assert_eq!(headers.get(header::CONTENT_TYPE).unwrap(), "image/png");
    let avatar_cache = headers
        .get(header::CACHE_CONTROL)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(
        avatar_cache.contains("public") && avatar_cache.contains("max-age=604800"),
        "unexpected avatar cache-control: {avatar_cache}"
    );
    let avatar_etag = headers
        .get(header::ETAG)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    let (status, _, bytes_304) = raw_get(
        &app,
        &format!("/api/v1/media/{a_att}/content"),
        None,
        Some(&avatar_etag),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert!(bytes_304.is_empty());

    // All avatar-bearing DTOs return the same stable URL.
    let friends = app.get("/api/v1/friends", Some(&bob.token)).await;
    let friend_alice = friends
        .arr("items")
        .iter()
        .find(|i| i["user"]["id"] == alice.id)
        .unwrap_or_else(|| panic!("alice friend item missing: {}", friends.body));
    assert_eq!(friend_alice["user"]["avatar_url"], a_url);
    let bootstrap = app.get("/api/v1/sync/bootstrap", Some(&alice.token)).await;
    assert_eq!(bootstrap.body["me"]["avatar_url"], a_url);
    let convs = app.get("/api/v1/conversations", Some(&bob.token)).await;
    let direct = convs
        .arr("items")
        .iter()
        .find(|c| c["id"] == conv_id)
        .unwrap_or_else(|| panic!("direct conversation missing: {}", convs.body));
    assert_eq!(direct["peer"]["avatar_url"], a_url);
    let group = app
        .post(
            "/api/v1/groups",
            Some(&alice.token),
            Some(json!({"name": "Avatar Group", "member_ids": [bob.id]})),
        )
        .await;
    assert_eq!(group.status, StatusCode::CREATED, "{}", group.body);
    let gid = group.body["id"].as_str().unwrap();
    let members = app
        .get(&format!("/api/v1/groups/{gid}/members"), Some(&bob.token))
        .await;
    let alice_member = members
        .arr("items")
        .iter()
        .find(|m| m["user"]["id"] == alice.id)
        .unwrap_or_else(|| panic!("alice group member missing: {}", members.body));
    assert_eq!(alice_member["user"]["avatar_url"], a_url);
    let moment_feed = app.get("/api/v1/moments/feed", Some(&bob.token)).await;
    let author = moment_feed
        .arr("items")
        .iter()
        .find(|m| m["author"]["id"] == alice.id)
        .unwrap_or_else(|| panic!("alice moment missing: {}", moment_feed.body));
    assert_eq!(author["author"]["avatar_url"], a_url);

    // Legacy stored avatar_url (old presigned object-key URL) is upgraded on read.
    let (b_att, _) = upload_complete(&app, &bob.token, "avatar", "legacy.png", "image/png").await;
    let legacy_url = format!(
        "https://82.156.99.214/zakchat-media/u/{}/avatar/{}/legacy.png?X-Amz-Signature=dead",
        bob.id, b_att
    );
    let patched = app
        .patch(
            "/api/v1/me",
            Some(&bob.token),
            json!({"avatar_url": legacy_url}),
        )
        .await;
    assert_eq!(patched.status, StatusCode::OK, "{}", patched.body);
    let bob_view = app
        .get(&format!("/api/v1/users/{}", bob.id), Some(&carol.token))
        .await;
    let upgraded = bob_view.body["avatar_url"]
        .as_str()
        .unwrap_or_else(|| panic!("legacy avatar not upgraded: {}", bob_view.body));
    assert!(
        upgraded.starts_with(&format!(
            "http://localhost:8080/api/v1/media/{b_att}/content?token="
        )),
        "unexpected upgraded avatar url: {upgraded}"
    );
    let (status, _, bytes) = raw_get(&app, path_of(upgraded), None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes, IMAGE_BYTES);

    // Non-image files use attachment disposition.
    let (f_att, f_url) =
        upload_complete(&app, &bob.token, "chat_file", "doc.pdf", "application/pdf").await;
    let (status, headers, _) = raw_get(&app, path_of(&f_url), Some(&bob.token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers
        .get(header::CONTENT_DISPOSITION)
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("attachment;"));
    let _ = FILE_BYTES;

    // Deleted attachments are no longer readable even with a previously issued token.
    let (loose_id, loose_url) =
        upload_complete(&app, &alice.token, "moment_image", "loose.png", "image/png").await;
    let deleted = app
        .delete(&format!("/api/v1/media/{loose_id}"), Some(&alice.token))
        .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);
    let (status, _, body) = raw_get(&app, path_of(&loose_url), None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    assert_eq!(body["error"]["code"], "not_found");

    // Unknown attachment -> 404.
    let (status, _, _) = raw_get(
        &app,
        "/api/v1/media/00000000-0000-0000-0000-000000000099/content",
        Some(&alice.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let _ = f_att;
}
