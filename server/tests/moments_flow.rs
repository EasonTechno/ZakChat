mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::{json, Value};
use uuid::Uuid;

async fn post_moment(app: &TestApp, token: &str, body: Value) -> TestResponse {
    app.post("/api/v1/moments", Some(token), Some(body)).await
}

#[tokio::test]
async fn publish_feed_visibility_media_and_validation() {
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;
    let carol = user(&app, "carol_01", "Carol").await;
    befriend(&app, &alice, &bob).await;

    let img1 = upload_ready(&app, &alice.token, "moment_image", "one.png", "image/png").await;
    let img2 = upload_ready(&app, &alice.token, "moment_image", "two.jpg", "image/jpeg").await;
    let img3 = upload_ready(&app, &alice.token, "moment_image", "three.png", "image/png").await;
    let chat_img = upload_ready(&app, &alice.token, "chat_image", "wrong.png", "image/png").await;
    let bob_img = upload_ready(&app, &bob.token, "moment_image", "bob.png", "image/png").await;

    let public = post_moment(
        &app,
        &alice.token,
        json!({"content": "public post", "visibility": "public"}),
    )
    .await;
    assert_eq!(public.status, StatusCode::CREATED, "{}", public.body);
    assert_eq!(public.body["visibility"], "public");
    assert_eq!(public.body["is_mine"], true);
    assert_eq!(public.body["liked_by_me"], false);
    assert_eq!(public.body["like_count"], 0);
    assert_eq!(public.body["comment_count"], 0);
    assert_eq!(public.body["author"]["id"], alice.id);
    assert!(public.arr("media").is_empty());

    let friends_moment = post_moment(
        &app,
        &alice.token,
        json!({
            "content": "friends post", "visibility": "friends",
            "media": [{"attachment_id": img1, "width": 640, "height": 480}, {"attachment_id": img2}]
        }),
    )
    .await;
    assert_eq!(
        friends_moment.status,
        StatusCode::CREATED,
        "{}",
        friends_moment.body
    );
    assert_eq!(friends_moment.body["visibility"], "friends");
    let media = friends_moment.arr("media");
    assert_eq!(media.len(), 2);
    assert_eq!(media[0]["attachment_id"], img1);
    assert_eq!(media[0]["position"], 0);
    assert_eq!(media[0]["width"], 640);
    let moment_url = media[0]["url"].as_str().unwrap();
    assert!(moment_url.starts_with("http://localhost:8080/api/v1/media/"));
    assert!(moment_url.contains("/content?token="));
    assert!(media[0]["url_expires_at"].is_null());
    assert_eq!(media[1]["position"], 1);
    // Default visibility is friends.
    let default_vis = post_moment(&app, &alice.token, json!({"content": "default vis"})).await;
    assert_eq!(default_vis.body["visibility"], "friends");

    // Validation
    let empty = post_moment(&app, &alice.token, json!({"content": "   "})).await;
    assert_error(&empty, StatusCode::UNPROCESSABLE_ENTITY, "validation_error");
    let too_long = post_moment(&app, &alice.token, json!({"content": "x".repeat(2001)})).await;
    assert_error(
        &too_long,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let many: Vec<Value> = (0..10).map(|_| json!({"attachment_id": img1})).collect();
    let too_many = post_moment(&app, &alice.token, json!({"media": many})).await;
    assert_error(
        &too_many,
        StatusCode::PAYLOAD_TOO_LARGE,
        "too_many_attachments",
    );
    let wrong_purpose = post_moment(
        &app,
        &alice.token,
        json!({"media": [{"attachment_id": chat_img}]}),
    )
    .await;
    assert_error(
        &wrong_purpose,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let not_owner = post_moment(
        &app,
        &alice.token,
        json!({"media": [{"attachment_id": bob_img}]}),
    )
    .await;
    assert_error(&not_owner, StatusCode::FORBIDDEN, "forbidden");
    let duplicate = post_moment(
        &app,
        &alice.token,
        json!({"media": [{"attachment_id": img1}, {"attachment_id": img1}]}),
    )
    .await;
    assert_error(
        &duplicate,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let reused = post_moment(
        &app,
        &alice.token,
        json!({"media": [{"attachment_id": img1}]}),
    )
    .await;
    assert_error(
        &reused,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let bad_vis = post_moment(
        &app,
        &alice.token,
        json!({"content": "x", "visibility": "private"}),
    )
    .await;
    assert_eq!(bad_vis.status, StatusCode::BAD_REQUEST);

    // Feed visibility
    let bob_feed = app.get("/api/v1/moments/feed", Some(&bob.token)).await;
    assert_eq!(bob_feed.status, StatusCode::OK, "{}", bob_feed.body);
    let bob_ids: Vec<&str> = bob_feed
        .arr("items")
        .iter()
        .map(|m| m["id"].as_str().unwrap())
        .collect();
    assert!(bob_ids.contains(&public.id()));
    assert!(bob_ids.contains(&friends_moment.id()));
    assert_eq!(bob_ids.len(), 3);
    let carol_feed = app.get("/api/v1/moments/feed", Some(&carol.token)).await;
    let carol_ids: Vec<&str> = carol_feed
        .arr("items")
        .iter()
        .map(|m| m["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        carol_ids,
        vec![public.id()],
        "non-friends only see public moments"
    );

    // User moments visibility
    let bob_user = app
        .get(
            &format!("/api/v1/users/{}/moments", alice.id),
            Some(&bob.token),
        )
        .await;
    assert_eq!(bob_user.arr("items").len(), 3);
    let carol_user = app
        .get(
            &format!("/api/v1/users/{}/moments", alice.id),
            Some(&carol.token),
        )
        .await;
    assert_eq!(carol_user.arr("items").len(), 1);
    let ghost_user = app
        .get(
            "/api/v1/users/00000000-0000-0000-0000-000000000099/moments",
            Some(&carol.token),
        )
        .await;
    assert_error(&ghost_user, StatusCode::NOT_FOUND, "not_found");

    // Detail visibility
    let carol_friends = app
        .get(
            &format!("/api/v1/moments/{}", friends_moment.id()),
            Some(&carol.token),
        )
        .await;
    assert_error(&carol_friends, StatusCode::NOT_FOUND, "not_found");
    assert_eq!(
        app.get(
            &format!("/api/v1/moments/{}", friends_moment.id()),
            Some(&bob.token)
        )
        .await
        .status,
        StatusCode::OK
    );
    assert_eq!(
        app.get(
            &format!("/api/v1/moments/{}", public.id()),
            Some(&carol.token)
        )
        .await
        .status,
        StatusCode::OK
    );

    // Unfriend hides friends-only content
    app.delete(&format!("/api/v1/friends/{}", alice.id), Some(&bob.token))
        .await;
    assert_error(
        &app.get(
            &format!("/api/v1/moments/{}", friends_moment.id()),
            Some(&bob.token),
        )
        .await,
        StatusCode::NOT_FOUND,
        "not_found",
    );
    let bob_feed_after = app.get("/api/v1/moments/feed", Some(&bob.token)).await;
    assert_eq!(bob_feed_after.arr("items").len(), 1);
    assert_eq!(bob_feed_after.body["items"][0]["id"], public.id());

    // Feed pagination
    let page1 = app
        .get("/api/v1/moments/feed?limit=1", Some(&alice.token))
        .await;
    assert_eq!(page1.status, StatusCode::OK, "{}", page1.body);
    assert_eq!(page1.arr("items").len(), 1);
    assert_eq!(page1.body["has_more"], true);
    let cursor = page1.body["next_cursor"].as_str().unwrap().to_string();
    let page2 = app
        .get(
            &format!("/api/v1/moments/feed?limit=10&cursor={cursor}"),
            Some(&carol.token),
        )
        .await;
    assert_eq!(page2.status, StatusCode::OK, "{}", page2.body);
    assert_eq!(page2.arr("items").len(), 1);
    assert_eq!(page2.body["items"][0]["id"], public.id());
    let bad_cursor = app
        .get("/api/v1/moments/feed?cursor=not-valid", Some(&alice.token))
        .await;
    assert_error(
        &bad_cursor,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let _ = img3;
}

#[tokio::test]
async fn likes_comments_and_delete() {
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;
    let carol = user(&app, "carol_01", "Carol").await;

    let public = post_moment(
        &app,
        &alice.token,
        json!({"content": "likes here", "visibility": "public"}),
    )
    .await;
    let moment_id = public.id().to_string();
    let other = post_moment(
        &app,
        &alice.token,
        json!({"content": "other", "visibility": "public"}),
    )
    .await;
    let friends_only = post_moment(
        &app,
        &alice.token,
        json!({"content": "close friends", "visibility": "friends"}),
    )
    .await;

    // Likes
    let like = app
        .put(
            &format!("/api/v1/moments/{moment_id}/like"),
            Some(&bob.token),
            json!({}),
        )
        .await;
    assert_eq!(like.status, StatusCode::OK, "{}", like.body);
    assert_eq!(like.body["liked_by_me"], true);
    assert_eq!(like.body["like_count"], 1);
    let like_again = app
        .put(
            &format!("/api/v1/moments/{moment_id}/like"),
            Some(&bob.token),
            json!({}),
        )
        .await;
    assert_eq!(like_again.body["like_count"], 1);
    let carol_like = app
        .put(
            &format!("/api/v1/moments/{moment_id}/like"),
            Some(&carol.token),
            json!({}),
        )
        .await;
    assert_eq!(carol_like.body["like_count"], 2);
    let detail_bob = app
        .get(&format!("/api/v1/moments/{moment_id}"), Some(&bob.token))
        .await;
    assert_eq!(detail_bob.body["liked_by_me"], true);
    assert_eq!(detail_bob.body["like_count"], 2);
    let detail_carol = app
        .get(&format!("/api/v1/moments/{moment_id}"), Some(&carol.token))
        .await;
    assert_eq!(detail_carol.body["liked_by_me"], true);
    let likes = app
        .get(
            &format!("/api/v1/moments/{moment_id}/likes"),
            Some(&bob.token),
        )
        .await;
    assert_eq!(likes.status, StatusCode::OK, "{}", likes.body);
    assert_eq!(likes.arr("items").len(), 2);
    let unlike = app
        .delete(
            &format!("/api/v1/moments/{moment_id}/like"),
            Some(&bob.token),
        )
        .await;
    assert_eq!(unlike.status, StatusCode::OK);
    assert_eq!(unlike.body["liked_by_me"], false);
    assert_eq!(unlike.body["like_count"], 1);
    let unlike_again = app
        .delete(
            &format!("/api/v1/moments/{moment_id}/like"),
            Some(&bob.token),
        )
        .await;
    assert_eq!(unlike_again.body["like_count"], 1);
    let hidden_like = app
        .put(
            &format!("/api/v1/moments/{}/like", friends_only.id()),
            Some(&bob.token),
            json!({}),
        )
        .await;
    assert_error(&hidden_like, StatusCode::NOT_FOUND, "not_found");

    // Comments and replies
    let c1 = app
        .post(
            &format!("/api/v1/moments/{moment_id}/comments"),
            Some(&bob.token),
            Some(json!({"content": "first!"})),
        )
        .await;
    assert_eq!(c1.status, StatusCode::CREATED, "{}", c1.body);
    assert_eq!(c1.body["author"]["id"], bob.id);
    assert_eq!(c1.body["content"], "first!");
    assert!(c1.body["reply_to_comment_id"].is_null());
    assert_eq!(c1.body["deleted"], false);
    let c1_id = c1.id().to_string();
    let reply = app
        .post(
            &format!("/api/v1/moments/{moment_id}/comments"),
            Some(&carol.token),
            Some(json!({
                "content": "agree", "reply_to_comment_id": c1_id
            })),
        )
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    assert_eq!(reply.body["reply_to_comment_id"], c1_id);
    assert_eq!(reply.body["author"]["id"], carol.id);

    let cross = app
        .post(
            &format!("/api/v1/moments/{}/comments", other.id()),
            Some(&carol.token),
            Some(json!({
                "content": "cross", "reply_to_comment_id": c1_id
            })),
        )
        .await;
    assert_error(&cross, StatusCode::UNPROCESSABLE_ENTITY, "validation_error");
    let empty = app
        .post(
            &format!("/api/v1/moments/{moment_id}/comments"),
            Some(&bob.token),
            Some(json!({"content": "  "})),
        )
        .await;
    assert_error(&empty, StatusCode::UNPROCESSABLE_ENTITY, "validation_error");
    let long = app
        .post(
            &format!("/api/v1/moments/{moment_id}/comments"),
            Some(&bob.token),
            Some(json!({"content": "x".repeat(501)})),
        )
        .await;
    assert_error(&long, StatusCode::UNPROCESSABLE_ENTITY, "validation_error");
    let hidden_comment = app
        .post(
            &format!("/api/v1/moments/{}/comments", friends_only.id()),
            Some(&bob.token),
            Some(json!({"content": "psst"})),
        )
        .await;
    assert_error(&hidden_comment, StatusCode::NOT_FOUND, "not_found");

    let list = app
        .get(
            &format!("/api/v1/moments/{moment_id}/comments"),
            Some(&carol.token),
        )
        .await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.body);
    let comments = list.arr("items");
    assert_eq!(comments.len(), 2);
    assert_eq!(comments[0]["id"], c1_id);
    assert_eq!(comments[1]["id"], reply.id());
    let detail = app
        .get(&format!("/api/v1/moments/{moment_id}"), Some(&carol.token))
        .await;
    assert_eq!(detail.body["comment_count"], 2);

    // Delete comments: author or moment author only
    let wrong_delete = app
        .delete(
            &format!("/api/v1/moments/{moment_id}/comments/{}", reply.id()),
            Some(&bob.token),
        )
        .await;
    assert_error(&wrong_delete, StatusCode::FORBIDDEN, "forbidden");
    let author_delete = app
        .delete(
            &format!("/api/v1/moments/{moment_id}/comments/{}", reply.id()),
            Some(&carol.token),
        )
        .await;
    assert_eq!(author_delete.status, StatusCode::NO_CONTENT);
    let moment_owner_delete = app
        .delete(
            &format!("/api/v1/moments/{moment_id}/comments/{c1_id}"),
            Some(&alice.token),
        )
        .await;
    assert_eq!(moment_owner_delete.status, StatusCode::NO_CONTENT);
    let detail_after = app
        .get(&format!("/api/v1/moments/{moment_id}"), Some(&carol.token))
        .await;
    assert_eq!(detail_after.body["comment_count"], 0);
    assert!(app
        .get(
            &format!("/api/v1/moments/{moment_id}/comments"),
            Some(&carol.token)
        )
        .await
        .arr("items")
        .is_empty());

    // Delete moment
    let not_author = app
        .delete(&format!("/api/v1/moments/{moment_id}"), Some(&bob.token))
        .await;
    assert_error(&not_author, StatusCode::FORBIDDEN, "forbidden");
    let deleted = app
        .delete(&format!("/api/v1/moments/{moment_id}"), Some(&alice.token))
        .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);
    assert_error(
        &app.get(&format!("/api/v1/moments/{moment_id}"), Some(&alice.token))
            .await,
        StatusCode::NOT_FOUND,
        "not_found",
    );
    assert_error(
        &app.put(
            &format!("/api/v1/moments/{moment_id}/like"),
            Some(&bob.token),
            json!({}),
        )
        .await,
        StatusCode::NOT_FOUND,
        "not_found",
    );
    assert_error(
        &app.post(
            &format!("/api/v1/moments/{moment_id}/comments"),
            Some(&bob.token),
            Some(json!({"content": "hi"})),
        )
        .await,
        StatusCode::NOT_FOUND,
        "not_found",
    );
    assert_error(
        &app.delete(&format!("/api/v1/moments/{moment_id}"), Some(&alice.token))
            .await,
        StatusCode::NOT_FOUND,
        "not_found",
    );
    let _ = Uuid::new_v4();
}
