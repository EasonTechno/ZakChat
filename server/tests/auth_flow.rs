mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn register_login_me_and_im_credentials() {
    let app = test_app().await;
    let res = register(&app, "alice_01", "Alice").await;
    assert_eq!(res.status, StatusCode::CREATED, "{}", res.body);
    assert_eq!(res.body["token_type"], "Bearer");
    assert_eq!(res.body["expires_in"], 900);
    assert_eq!(res.body["refresh_expires_in"], 30 * 86_400);
    assert_eq!(res.body["user"]["zak_id"], "alice_01");
    assert_eq!(res.body["user"]["relationship"], "self");
    assert_eq!(res.body["device"]["device_id"], "device-alice_01-01");
    assert!(res.body["im"]["im_user_id"]
        .as_str()
        .unwrap()
        .starts_with("u"));
    assert!(res.body["im"]["token"].as_str().unwrap().len() > 20);
    assert_eq!(res.body["im"]["tcp_port"], 8901);
    let access = res.str("access_token").to_string();

    let me = app.get("/api/v1/me", Some(&access)).await;
    assert_eq!(me.status, StatusCode::OK, "{}", me.body);
    assert_eq!(me.body["zak_id"], "alice_01");
    assert_eq!(me.body["display_name"], "Alice");
    assert_eq!(me.body["unread_total"], 0);
    assert_eq!(me.body["relationship"], "self");
    assert!(me.body.get("password_hash").is_none());

    // login by username and by zak_id
    for identifier in ["alice_01", res.body["user"]["zak_id"].as_str().unwrap()] {
        let login = app.post("/api/v1/auth/login", None, Some(json!({
            "identifier": identifier, "password": "password123", "device": device("device-alice_01-02")
        }))).await;
        assert_eq!(
            login.status,
            StatusCode::OK,
            "login by {identifier}: {}",
            login.body
        );
        assert_eq!(login.body["user"]["id"], me.body["id"]);
        assert_ne!(login.str("access_token"), access);
    }

    let wrong = app.post("/api/v1/auth/login", None, Some(json!({
        "identifier": "alice_01", "password": "wrong-password", "device": device("device-alice_01-02")
    }))).await;
    assert_error(&wrong, StatusCode::UNAUTHORIZED, "invalid_credentials");
    let unknown = app.post("/api/v1/auth/login", None, Some(json!({
        "identifier": "nobody", "password": "password123", "device": device("device-nobody-01")
    }))).await;
    assert_error(&unknown, StatusCode::UNAUTHORIZED, "invalid_credentials");
}

#[tokio::test]
async fn register_validation_and_duplicate_username() {
    let app = test_app().await;
    let bad_user = register(&app, "ab", "Too Short").await;
    assert_error(
        &bad_user,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    assert_eq!(bad_user.body["error"]["details"]["field"], "username");
    assert_error(
        &register(&app, "bad-name", "Bad").await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let short_pw = app.post("/api/v1/auth/register", None, Some(json!({
        "username": "bob_01", "password": "short", "display_name": "Bob", "device": device("device-bob_01-01")
    }))).await;
    assert_error(
        &short_pw,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    assert_error(
        &register(&app, "bob_01", "   ").await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let bad_device = register_with(&app, "bob_01", "Bob", "short").await;
    assert_error(
        &bad_device,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );

    let ok = register(&app, "bob_01", "Bob").await;
    assert_eq!(ok.status, StatusCode::CREATED);
    let dup = register(&app, "bob_01", "Bob Again").await;
    assert_error(&dup, StatusCode::CONFLICT, "username_taken");
    // username is case-insensitive (normalized lowercase)
    let dup_upper = register(&app, "BOB_01", "Bob Again").await;
    assert_error(&dup_upper, StatusCode::CONFLICT, "username_taken");
}

#[tokio::test]
async fn refresh_rotation_reuse_detection_and_logout() {
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice").await;

    let rotated = app
        .post(
            "/api/v1/auth/refresh",
            None,
            Some(json!({
                "refresh_token": alice.refresh_token, "device_id": alice.device_id
            })),
        )
        .await;
    assert_eq!(rotated.status, StatusCode::OK, "{}", rotated.body);
    let new_refresh = rotated.str("refresh_token").to_string();
    let new_access = rotated.str("access_token").to_string();
    assert_ne!(new_refresh, alice.refresh_token);

    // Reusing the old refresh token is detected and revokes the whole family.
    let replay = app
        .post(
            "/api/v1/auth/refresh",
            None,
            Some(json!({
                "refresh_token": alice.refresh_token, "device_id": alice.device_id
            })),
        )
        .await;
    assert_error(&replay, StatusCode::UNAUTHORIZED, "refresh_token_reused");

    // The rotated token belonged to the same family and is now revoked too.
    let family_revoked = app
        .post(
            "/api/v1/auth/refresh",
            None,
            Some(json!({
                "refresh_token": new_refresh, "device_id": alice.device_id
            })),
        )
        .await;
    assert_error(
        &family_revoked,
        StatusCode::UNAUTHORIZED,
        "refresh_token_invalid",
    );
    assert_eq!(
        app.get("/api/v1/me", Some(&new_access)).await.status,
        StatusCode::OK
    );

    // Wrong device id on a fresh session.
    let fresh = login_user(&app, "alice_01", "device-alice_01-02").await;
    let wrong_device = app
        .post(
            "/api/v1/auth/refresh",
            None,
            Some(json!({
                "refresh_token": fresh.str("refresh_token"), "device_id": alice.device_id
            })),
        )
        .await;
    assert_error(
        &wrong_device,
        StatusCode::UNAUTHORIZED,
        "refresh_token_invalid",
    );

    // Logout revokes the current device session and tokens immediately fail.
    let access = fresh.str("access_token").to_string();
    let logout = app
        .post("/api/v1/auth/logout", Some(&access), Some(json!({})))
        .await;
    assert_eq!(logout.status, StatusCode::NO_CONTENT, "{}", logout.body);
    assert_error(
        &app.get("/api/v1/me", Some(&access)).await,
        StatusCode::UNAUTHORIZED,
        "unauthorized",
    );
    let refresh_after = app
        .post(
            "/api/v1/auth/refresh",
            None,
            Some(json!({
                "refresh_token": fresh.str("refresh_token"), "device_id": "device-alice_01-02"
            })),
        )
        .await;
    assert_error(
        &refresh_after,
        StatusCode::UNAUTHORIZED,
        "refresh_token_invalid",
    );
}

#[tokio::test]
async fn profile_password_and_device_management() {
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice").await;
    let second = login_user(&app, "alice_01", "device-alice_01-02").await;
    let second_token = second.str("access_token").to_string();
    let second_refresh = second.str("refresh_token").to_string();

    let avatar = upload_ready(&app, &alice.token, "avatar", "me.png", "image/png").await;
    let updated = app
        .patch(
            "/api/v1/me",
            Some(&alice.token),
            json!({
                "display_name": "  Alice W.  ", "bio": "hello", "avatar_attachment_id": avatar
            }),
        )
        .await;
    assert_eq!(updated.status, StatusCode::OK, "{}", updated.body);
    assert_eq!(updated.body["display_name"], "Alice W.");
    assert_eq!(updated.body["bio"], "hello");
    assert!(updated.body["avatar_url"]
        .as_str()
        .unwrap()
        .contains("/api/v1/media/"));
    assert!(updated.body["avatar_url"]
        .as_str()
        .unwrap()
        .contains("/content?token="));
    let cleared = app
        .patch(
            "/api/v1/me",
            Some(&alice.token),
            json!({"avatar_attachment_id": null}),
        )
        .await;
    assert_eq!(cleared.status, StatusCode::OK);
    assert!(cleared.body["avatar_url"].is_null());

    // Avatar attachment must be own, ready and purpose=avatar.
    let msg_img = upload_ready(&app, &alice.token, "chat_image", "x.png", "image/png").await;
    let bad_avatar = app
        .patch(
            "/api/v1/me",
            Some(&alice.token),
            json!({"avatar_attachment_id": msg_img}),
        )
        .await;
    assert_error(
        &bad_avatar,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );

    // Devices
    let devices = app.get("/api/v1/me", Some(&alice.token)).await;
    assert!(devices.body["id"].is_string());
    let device_update = app.put("/api/v1/me/devices/device-alice_01-02", Some(&alice.token), json!({
        "name": "Tablet", "push_provider": "fcm", "push_token": "tok-1", "push_enabled": true
    })).await;
    assert_eq!(
        device_update.status,
        StatusCode::OK,
        "{}",
        device_update.body
    );
    assert_eq!(device_update.body["name"], "Tablet");
    assert_eq!(device_update.body["push_enabled"], true);
    let unknown_device = app
        .put(
            "/api/v1/me/devices/device-ghost-01",
            Some(&alice.token),
            json!({"name": "x"}),
        )
        .await;
    assert_error(&unknown_device, StatusCode::NOT_FOUND, "not_found");

    // Change password revokes other device sessions; old password rejected.
    let wrong_old = app
        .put(
            "/api/v1/me/password",
            Some(&alice.token),
            json!({"old_password": "nope", "new_password": "newpassword123"}),
        )
        .await;
    assert_error(
        &wrong_old,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let changed = app
        .put(
            "/api/v1/me/password",
            Some(&alice.token),
            json!({"old_password": "password123", "new_password": "newpassword123"}),
        )
        .await;
    assert_eq!(changed.status, StatusCode::NO_CONTENT, "{}", changed.body);
    // Password change bumps token_version: old access tokens (current and
    // other devices) are rejected immediately instead of staying valid 15min.
    assert_error(
        &app.get("/api/v1/me", Some(&alice.token)).await,
        StatusCode::UNAUTHORIZED,
        "token_revoked",
    );
    assert_error(
        &app.get("/api/v1/me", Some(&second_token)).await,
        StatusCode::UNAUTHORIZED,
        "token_revoked",
    );
    // The current device's refresh session remains valid.
    let refreshed = app
        .post(
            "/api/v1/auth/refresh",
            None,
            Some(json!({"refresh_token": alice.refresh_token, "device_id": alice.device_id})),
        )
        .await;
    assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.body);
    let alice_token = refreshed.str("access_token").to_string();
    let second_refresh_after = app
        .post(
            "/api/v1/auth/refresh",
            None,
            Some(json!({"refresh_token": second_refresh, "device_id": "device-alice_01-02"})),
        )
        .await;
    assert_error(
        &second_refresh_after,
        StatusCode::UNAUTHORIZED,
        "refresh_token_invalid",
    );
    let old_login = app.post("/api/v1/auth/login", None, Some(json!({"identifier": "alice_01", "password": "password123", "device": device("device-alice_01-03")}))).await;
    assert_error(&old_login, StatusCode::UNAUTHORIZED, "invalid_credentials");
    let new_login = app.post("/api/v1/auth/login", None, Some(json!({"identifier": "alice_01", "password": "newpassword123", "device": device("device-alice_01-03")}))).await;
    assert_eq!(new_login.status, StatusCode::OK);
    let _ = second_token;

    // Remove second device: its access token is rejected immediately.
    let login_device2 = app.post("/api/v1/auth/login", None, Some(json!({
        "identifier": "alice_01", "password": "newpassword123", "device": device("device-alice_01-04")
    }))).await;
    assert_eq!(
        login_device2.status,
        StatusCode::OK,
        "{}",
        login_device2.body
    );
    let token2 = login_device2.str("access_token").to_string();
    let deleted = app
        .delete("/api/v1/me/devices/device-alice_01-04", Some(&alice_token))
        .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);
    assert_error(
        &app.get("/api/v1/me", Some(&token2)).await,
        StatusCode::UNAUTHORIZED,
        "unauthorized",
    );
}

#[tokio::test]
async fn virtual_login_forbidden_and_any_user_can_create_virtual_contact() {
    let app = test_app().await;
    let owner = user(&app, "owner_01", "Owner").await;
    let contact_id = create_virtual(&app, &owner, "Mochi").await;
    let profile = app
        .get(&format!("/api/v1/users/{contact_id}"), Some(&owner.token))
        .await;
    assert_eq!(profile.status, StatusCode::OK);
    assert_eq!(profile.body["is_virtual"], true);
    let zak_id = profile.str("zak_id").to_string();
    assert!(zak_id.starts_with("vc_"));

    let login = app
        .post(
            "/api/v1/auth/login",
            None,
            Some(json!({
                "identifier": zak_id, "password": "password123", "device": device("device-ghost-01")
            })),
        )
        .await;
    assert_error(&login, StatusCode::FORBIDDEN, "virtual_login_forbidden");

    // 0.1.2: no Elite gate — any logged-in (non-elite) user can create virtual contacts.
    let app2 = test_app_without_elite().await;
    let plain = user(&app2, "plain_01", "Plain").await;
    let me = app2.get("/api/v1/me", Some(&plain.token)).await;
    assert_eq!(me.body["is_elite"], false);
    let created = app2
        .post(
            "/api/v1/virtual-contacts",
            Some(&plain.token),
            Some(json!({"display_name": "X", "persona": "P" })),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    assert_eq!(created.body["user"]["display_name"], "X");
    assert_eq!(created.body["owner_id"], plain.id);
    assert_eq!(created.body["policy"]["auto_accept_friends"], false);
}

#[tokio::test]
async fn error_envelope_request_id_and_input_errors() {
    let app = test_app().await;
    let malformed = app.post_raw("/api/v1/auth/login", None, "{not json").await;
    assert_error(&malformed, StatusCode::BAD_REQUEST, "bad_request");
    let header_id = malformed
        .headers
        .get("x-request-id")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert_eq!(header_id, malformed.request_id());
    assert!(header_id.starts_with("req_"));

    // Caller-provided X-Request-Id is echoed.
    let req = axum::http::Request::builder()
        .method("GET")
        .uri("/api/v1/me")
        .header("x-request-id", "req_custom_123")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = tower::ServiceExt::oneshot(app.router.clone(), req)
        .await
        .unwrap();
    assert_eq!(
        resp.headers()
            .get("x-request-id")
            .unwrap()
            .to_str()
            .unwrap(),
        "req_custom_123"
    );
    let bytes = http_body_util::BodyExt::collect(resp.into_body())
        .await
        .unwrap()
        .to_bytes();
    let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["error"]["request_id"], "req_custom_123");
    assert_eq!(body["error"]["code"], "unauthorized");

    let unknown_route = app.get("/api/v1/does-not-exist", None).await;
    assert_error(&unknown_route, StatusCode::NOT_FOUND, "not_found");
    let wrong_method = app.get("/api/v1/auth/login", None).await;
    assert_eq!(wrong_method.status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(
        app.get("/api/v1/auth/me", None).await.status,
        StatusCode::NOT_FOUND
    ); // not in contract

    let health = app.get("/healthz", None).await;
    assert_eq!(health.status, StatusCode::OK);
    assert_eq!(health.body["status"], "ok");
    let ready = app.get("/readyz", None).await;
    assert_eq!(ready.status, StatusCode::OK);
    let metrics = app.get("/metrics", None).await;
    assert_eq!(metrics.status, StatusCode::OK);
}

#[tokio::test]
async fn user_lookup_and_search() {
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice Wonderland").await;
    let bob = user(&app, "bob_01", "Bob Builder").await;
    let contact_id = create_virtual(&app, &alice, "Mochi Bot").await;

    let by_rain = app
        .get(
            &format!("/api/v1/users/by-zak-id/{}", bob.zak_id),
            Some(&alice.token),
        )
        .await;
    assert_eq!(by_rain.status, StatusCode::OK);
    assert_eq!(by_rain.body["relationship"], "none");
    let search = app
        .get("/api/v1/users/search?q=build", Some(&alice.token))
        .await;
    assert_eq!(search.status, StatusCode::OK, "{}", search.body);
    assert_eq!(search.arr("items").len(), 1);
    assert_eq!(search.body["items"][0]["id"], bob.id);
    let search_virtual = app
        .get("/api/v1/users/search?q=mochi", Some(&alice.token))
        .await;
    assert_eq!(search_virtual.arr("items")[0]["id"], contact_id);
    assert_eq!(search_virtual.body["items"][0]["is_virtual"], true);
    let missing = app
        .get(
            "/api/v1/users/00000000-0000-0000-0000-000000000099",
            Some(&alice.token),
        )
        .await;
    assert_error(&missing, StatusCode::NOT_FOUND, "not_found");
}
