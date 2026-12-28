mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::{json, Value};

async fn register_email(
    app: &TestApp,
    email: &str,
    display_name: Option<&str>,
    device_id: &str,
) -> TestResponse {
    let mut body = json!({
        "email": email,
        "password": "password123",
        "device": device(device_id),
    });
    if let Some(name) = display_name {
        body["display_name"] = json!(name);
    }
    app.post("/api/v1/auth/register", None, Some(body)).await
}

#[tokio::test]
async fn email_register_normalizes_login_refresh_me_and_profile_flags() {
    let app = test_app().await;
    let reg = register_email(&app, "  Alice.Wang@Gmail.COM ", None, "device-email-01").await;
    assert_eq!(reg.status, StatusCode::CREATED, "{}", reg.body);
    assert_eq!(reg.str("token_type"), "Bearer");
    assert!(!reg.str("access_token").is_empty());
    assert!(!reg.str("refresh_token").is_empty());
    let self_user = &reg.body["user"];
    assert_eq!(self_user["email"], "alice.wang@gmail.com");
    assert_eq!(self_user["display_name"], "");
    assert_eq!(self_user["profile_completed"], false);
    assert_eq!(self_user["relationship"], "self");
    let zak_id = self_user["zak_id"].as_str().unwrap().to_string();
    assert!(
        (4..=24).contains(&zak_id.len())
            && zak_id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
        "invalid zak_id: {zak_id}"
    );
    assert!(self_user.get("password_hash").is_none());
    let access = reg.str("access_token").to_string();
    let refresh = reg.str("refresh_token").to_string();
    let user_id = self_user["id"].as_str().unwrap().to_string();

    // /me exposes email + profile_completed; missing display_name and avatar.
    let me = app.get("/api/v1/me", Some(&access)).await;
    assert_eq!(me.status, StatusCode::OK, "{}", me.body);
    assert_eq!(me.body["email"], "alice.wang@gmail.com");
    assert_eq!(me.body["profile_completed"], false);
    assert_eq!(me.body["display_name"], "");
    assert_eq!(me.body["avatar_url"], Value::Null);

    // refresh rotation returns the same self profile fields.
    let refreshed = app
        .post(
            "/api/v1/auth/refresh",
            None,
            Some(json!({"refresh_token": refresh, "device_id": "device-email-01"})),
        )
        .await;
    assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.body);
    assert_eq!(refreshed.body["user"]["email"], "alice.wang@gmail.com");
    assert_eq!(refreshed.body["user"]["profile_completed"], false);
    assert_eq!(refreshed.body["user"]["id"], user_id);

    // Login accepts email case-insensitively via `email` or `identifier`.
    let login_email = app
        .post(
            "/api/v1/auth/login",
            None,
            Some(json!({
                "email": "ALICE.WANG@GMAIL.COM",
                "password": "password123",
                "device": device("device-email-02")
            })),
        )
        .await;
    assert_eq!(login_email.status, StatusCode::OK, "{}", login_email.body);
    assert_eq!(login_email.body["user"]["email"], "alice.wang@gmail.com");
    assert_eq!(login_email.body["user"]["profile_completed"], false);
    let login_identifier = app
        .post(
            "/api/v1/auth/login",
            None,
            Some(json!({
                "identifier": "Alice.Wang@Gmail.Com",
                "password": "password123",
                "device": device("device-email-03")
            })),
        )
        .await;
    assert_eq!(
        login_identifier.status,
        StatusCode::OK,
        "{}",
        login_identifier.body
    );
    assert_eq!(login_identifier.body["user"]["id"], user_id);
    let login_username_shorthand = app
        .post(
            "/api/v1/auth/login",
            None,
            Some(json!({
                "username": "ALICE.WANG@GMAIL.COM",
                "password": "password123",
                "device": device("device-email-04")
            })),
        )
        .await;
    assert_eq!(
        login_username_shorthand.status,
        StatusCode::OK,
        "{}",
        login_username_shorthand.body
    );

    // Unified login errors for wrong password / unknown email.
    let wrong_pw = app
        .post(
            "/api/v1/auth/login",
            None,
            Some(json!({
                "email": "alice.wang@gmail.com",
                "password": "wrong-password",
                "device": device("device-email-05")
            })),
        )
        .await;
    assert_error(&wrong_pw, StatusCode::UNAUTHORIZED, "invalid_credentials");
    let unknown = app
        .post(
            "/api/v1/auth/login",
            None,
            Some(json!({
                "email": "nobody@gmail.com",
                "password": "password123",
                "device": device("device-email-06")
            })),
        )
        .await;
    assert_error(&unknown, StatusCode::UNAUTHORIZED, "invalid_credentials");
    let missing_identifier = app
        .post(
            "/api/v1/auth/login",
            None,
            Some(json!({
                "password": "password123",
                "device": device("device-email-07")
            })),
        )
        .await;
    assert_error(
        &missing_identifier,
        StatusCode::UNAUTHORIZED,
        "invalid_credentials",
    );

    // Email + profile_completed stay private to self responses (/users/{id} unchanged).
    let bob = user(&app, "bob_01", "Bob").await;
    let public = app
        .get(&format!("/api/v1/users/{user_id}"), Some(&bob.token))
        .await;
    assert_eq!(public.status, StatusCode::OK, "{}", public.body);
    assert!(public.body.get("email").is_none(), "{}", public.body);
    assert!(
        public.body.get("profile_completed").is_none(),
        "{}",
        public.body
    );
}

#[tokio::test]
async fn email_register_validation_duplicates_and_domain_whitelist() {
    let app = test_app().await;
    let ok = register_email(&app, "bob@qq.com", Some("Bob"), "device-qq-01").await;
    assert_eq!(ok.status, StatusCode::CREATED, "{}", ok.body);
    assert_eq!(ok.body["user"]["email"], "bob@qq.com");
    assert_eq!(ok.body["user"]["profile_completed"], false, "no avatar yet");

    // Duplicate email (case-insensitive) -> 409 email_taken.
    let dup = register_email(&app, "BOB@QQ.COM", Some("Bob 2"), "device-qq-02").await;
    assert_error(&dup, StatusCode::CONFLICT, "email_taken");

    // Non-mainstream domain -> 400 email_domain_not_allowed.
    for domain in [
        "example.com",
        "mail.ru",
        "protonmail.com",
        "gmail.com.evil.io",
    ] {
        let bad = register_email(
            &app,
            &format!("user@{}", domain),
            Some("Nope"),
            "device-bad-domain",
        )
        .await;
        assert_error(&bad, StatusCode::BAD_REQUEST, "email_domain_not_allowed");
        assert!(bad.body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("qq.com"));
    }

    // Malformed emails -> 422 validation_error (field=email).
    for email in [
        "",
        "not-an-email",
        "@gmail.com",
        "a@",
        "a..b@gmail.com",
        "a b@gmail.com",
        "a@-gmail.com",
    ] {
        let bad = register_email(&app, email, Some("Bad"), "device-bad-format").await;
        assert_error(&bad, StatusCode::UNPROCESSABLE_ENTITY, "validation_error");
        assert_eq!(
            bad.body["error"]["details"]["field"], "email",
            "{}",
            bad.body
        );
    }

    // Short password still validates; missing display_name is allowed only for
    // email registration (defaults to empty -> profile_completed false).
    let short_pw = app
        .post(
            "/api/v1/auth/register",
            None,
            Some(json!({
                "email": "shortpw@gmail.com",
                "password": "short",
                "device": device("device-shortpw")
            })),
        )
        .await;
    assert_error(
        &short_pw,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );

    // Every configured mainstream domain is accepted.
    let domains = [
        "qq.com",
        "foxmail.com",
        "163.com",
        "126.com",
        "yeah.net",
        "gmail.com",
        "outlook.com",
        "hotmail.com",
        "live.com",
        "icloud.com",
        "me.com",
        "yahoo.com",
        "sina.com",
        "sohu.com",
        "139.com",
        "189.cn",
    ];
    for (i, domain) in domains.iter().enumerate() {
        let email = format!("allowed.user{}@{}", i, domain);
        let res = register_email(&app, &email, None, &format!("device-allow-{:02}", i)).await;
        assert_eq!(
            res.status,
            StatusCode::CREATED,
            "domain {domain} rejected: {}",
            res.body
        );
        assert_eq!(res.body["user"]["email"], email);
    }

    // Virtual contacts remain non-loginable.
    let owner = user(&app, "owner_01", "Owner").await;
    let contact_id = create_virtual(&app, &owner, "Mochi").await;
    let profile = app
        .get(&format!("/api/v1/users/{contact_id}"), Some(&owner.token))
        .await;
    let vc_zak_id = profile.body["zak_id"].as_str().unwrap().to_string();
    let virtual_login = app
        .post(
            "/api/v1/auth/login",
            None,
            Some(json!({
                "identifier": vc_zak_id,
                "password": "password123",
                "device": device("device-vc-login")
            })),
        )
        .await;
    assert_error(
        &virtual_login,
        StatusCode::FORBIDDEN,
        "virtual_login_forbidden",
    );
}

#[tokio::test]
async fn profile_completed_flow_with_avatar_url_and_avatar_attachment() {
    let app = test_app().await;
    let reg = register_email(&app, "carol@163.com", None, "device-profile-01").await;
    assert_eq!(reg.status, StatusCode::CREATED, "{}", reg.body);
    let token = reg.str("access_token").to_string();

    // Avatar only, no display_name -> still incomplete.
    let url = "https://cdn.example.com/avatars/carol.png";
    let p1 = app
        .patch(
            "/api/v1/me",
            Some(&token),
            json!({"avatar_url": url, "bio": "hello"}),
        )
        .await;
    assert_eq!(p1.status, StatusCode::OK, "{}", p1.body);
    assert_eq!(p1.body["avatar_url"], url);
    assert_eq!(p1.body["avatar_url_expires_at"], Value::Null);
    assert_eq!(p1.body["bio"], "hello");
    assert_eq!(p1.body["display_name"], "");
    assert_eq!(p1.body["profile_completed"], false);

    // display_name + avatar_url -> completed.
    let p2 = app
        .patch(
            "/api/v1/me",
            Some(&token),
            json!({"display_name": "  Carol  "}),
        )
        .await;
    assert_eq!(p2.status, StatusCode::OK, "{}", p2.body);
    assert_eq!(p2.body["display_name"], "Carol");
    assert_eq!(p2.body["email"], "carol@163.com");
    assert_eq!(p2.body["avatar_url"], url);
    assert_eq!(p2.body["profile_completed"], true);

    // /me, login and refresh all agree.
    let me = app.get("/api/v1/me", Some(&token)).await;
    assert_eq!(me.body["profile_completed"], true);
    let login = app
        .post(
            "/api/v1/auth/login",
            None,
            Some(json!({
                "email": "carol@163.com",
                "password": "password123",
                "device": device("device-profile-02")
            })),
        )
        .await;
    assert_eq!(login.status, StatusCode::OK, "{}", login.body);
    assert_eq!(login.body["user"]["profile_completed"], true);
    assert_eq!(login.body["user"]["avatar_url"], url);
    let refreshed = app
        .post(
            "/api/v1/auth/refresh",
            None,
            Some(json!({
                "refresh_token": login.body["refresh_token"],
                "device_id": "device-profile-02"
            })),
        )
        .await;
    assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.body);
    assert_eq!(refreshed.body["user"]["profile_completed"], true);

    // Invalid avatar URLs are rejected.
    for bad_url in [
        "not a url",
        "ftp://example.com/a.png",
        "javascript:alert(1)",
    ] {
        let res = app
            .patch("/api/v1/me", Some(&token), json!({"avatar_url": bad_url}))
            .await;
        assert_error(&res, StatusCode::UNPROCESSABLE_ENTITY, "validation_error");
        assert_eq!(res.body["error"]["details"]["field"], "avatar_url");
    }

    // Clearing avatar_url makes profile incomplete; setting it restores it.
    let cleared = app
        .patch("/api/v1/me", Some(&token), json!({"avatar_url": null}))
        .await;
    assert_eq!(cleared.status, StatusCode::OK, "{}", cleared.body);
    assert_eq!(cleared.body["avatar_url"], Value::Null);
    assert_eq!(cleared.body["profile_completed"], false);
    let restored = app
        .patch("/api/v1/me", Some(&token), json!({"avatar_url": url}))
        .await;
    assert_eq!(restored.body["profile_completed"], true);

    // Avatar attachment path also completes the profile and takes precedence.
    let avatar_id = upload_ready(&app, &token, "avatar", "carol.png", "image/png").await;
    let attached = app
        .patch(
            "/api/v1/me",
            Some(&token),
            json!({"avatar_attachment_id": avatar_id}),
        )
        .await;
    assert_eq!(attached.status, StatusCode::OK, "{}", attached.body);
    assert_eq!(attached.body["profile_completed"], true);
    let avatar_url = attached.body["avatar_url"].as_str().unwrap();
    assert!(avatar_url.starts_with("http://localhost:8080/api/v1/media/"));
    assert!(avatar_url.contains("/content?token="));
    assert!(attached.body["avatar_url_expires_at"].is_null());

    // Both fields at once -> validation error; clearing via attachment null.
    let both = app
        .patch(
            "/api/v1/me",
            Some(&token),
            json!({"avatar_attachment_id": avatar_id, "avatar_url": url}),
        )
        .await;
    assert_error(&both, StatusCode::UNPROCESSABLE_ENTITY, "validation_error");
    let cleared_att = app
        .patch(
            "/api/v1/me",
            Some(&token),
            json!({"avatar_attachment_id": null}),
        )
        .await;
    assert_eq!(cleared_att.status, StatusCode::OK, "{}", cleared_att.body);
    assert_eq!(cleared_att.body["avatar_url"], Value::Null);
    assert_eq!(cleared_att.body["profile_completed"], false);
    let custom_again = app
        .patch("/api/v1/me", Some(&token), json!({"avatar_url": url}))
        .await;
    assert_eq!(custom_again.body["profile_completed"], true);
    assert_eq!(custom_again.body["avatar_url"], url);

    // A second email user with display_name but no avatar starts incomplete.
    let dave = register_email(&app, "dave@126.com", Some("Dave"), "device-profile-03").await;
    assert_eq!(dave.status, StatusCode::CREATED, "{}", dave.body);
    assert_eq!(dave.body["user"]["profile_completed"], false);
    let dave_token = dave.str("access_token").to_string();
    let dave_done = app
        .patch(
            "/api/v1/me",
            Some(&dave_token),
            json!({"avatar_url": "https://cdn.example.com/dave.jpg"}),
        )
        .await;
    assert_eq!(dave_done.status, StatusCode::OK, "{}", dave_done.body);
    assert_eq!(dave_done.body["profile_completed"], true);
}
