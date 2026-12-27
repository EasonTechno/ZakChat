mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::http::StatusCode;
use chrono::{Duration, Utc};
use common::*;
use serde_json::{json, Value};
use uuid::Uuid;

use zakchat_server::config::Config;
use zakchat_server::models::email_code::{EmailCode, EmailCodePurpose};
use zakchat_server::services::auth::sha256_hex;
use zakchat_server::services::email_code::{verify_email_code, CODE_TTL_SECS, MAX_ATTEMPTS};
use zakchat_server::services::mail::{
    build_email_sender, EmailMessage, EmailSendError, EmailSender,
};
use zakchat_server::services::reply::StubReplyEngine;

struct CapturedSender {
    messages: Mutex<Vec<EmailMessage>>,
    fail: bool,
}

impl CapturedSender {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            messages: Mutex::new(Vec::new()),
            fail: false,
        })
    }

    fn failing() -> Arc<Self> {
        Arc::new(Self {
            messages: Mutex::new(Vec::new()),
            fail: true,
        })
    }

    fn messages(&self) -> Vec<EmailMessage> {
        self.messages.lock().unwrap().clone()
    }
}

#[async_trait]
impl EmailSender for CapturedSender {
    async fn send(&self, message: &EmailMessage) -> Result<(), EmailSendError> {
        if self.fail {
            return Err(EmailSendError::Rejected {
                status: 500,
                message: "mock failure".into(),
            });
        }
        self.messages.lock().unwrap().push(message.clone());
        Ok(())
    }
}

fn mail_config() -> Config {
    let mut config = Config::for_tests();
    config.mail_enabled = true;
    config.resend_api_key = Some("re_test_env_key_never_logged".into());
    config.mail_from = "ZakChat <no-reply@send.imnzak.cn>".into();
    config
}

async fn mail_app(sender: Arc<CapturedSender>) -> TestApp {
    build_test_app_with_email(
        mail_config(),
        Arc::new(StubReplyEngine),
        sender as Arc<dyn EmailSender>,
    )
    .await
}

fn extract_code(message: &EmailMessage) -> String {
    message
        .text
        .split(|c: char| !c.is_ascii_digit())
        .find(|part| part.len() == 6)
        .map(str::to_string)
        .unwrap_or_else(|| panic!("no 6-digit code in email text: {}", message.text))
}

fn wrong_code(code: &str) -> String {
    let n: u32 = code.parse().unwrap();
    format!("{:06}", (n + 1) % 1_000_000)
}

async fn post_email_code(app: &TestApp, email: &str, purpose: &str) -> TestResponse {
    app.post(
        "/api/v1/auth/email-code",
        None,
        Some(json!({"email": email, "purpose": purpose})),
    )
    .await
}

async fn register_with_code(
    app: &TestApp,
    email: &str,
    display_name: Option<&str>,
    code: &str,
    device_id: &str,
) -> TestResponse {
    let mut body = json!({
        "email": email,
        "password": "password123",
        "code": code,
        "device": device(device_id),
    });
    if let Some(name) = display_name {
        body["display_name"] = json!(name);
    }
    app.post("/api/v1/auth/register", None, Some(body)).await
}

#[allow(clippy::too_many_arguments)]
async fn seed_code(
    app: &TestApp,
    email: &str,
    purpose: EmailCodePurpose,
    code: &str,
    created_at: chrono::DateTime<Utc>,
    expires_at: chrono::DateTime<Utc>,
    attempts: i32,
    ip: Option<&str>,
) -> Uuid {
    let row = EmailCode {
        id: Uuid::new_v4(),
        email: email.to_string(),
        purpose,
        code_hash: sha256_hex(code),
        expires_at,
        attempts,
        consumed_at: None,
        ip: ip.map(str::to_string),
        created_at,
    };
    app.state
        .repos
        .email_codes
        .create_code(row)
        .await
        .unwrap()
        .id
}

async fn post_with_headers(
    app: &TestApp,
    uri: &str,
    body: Value,
    headers: &[(&str, &str)],
) -> TestResponse {
    use axum::body::Body;
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let mut builder = axum::http::Request::builder()
        .method("POST")
        .uri(uri)
        .header("content-type", "application/json");
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    let request = builder.body(Body::from(body.to_string())).unwrap();
    let response = app.router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    TestResponse {
        status,
        headers,
        body,
    }
}

#[tokio::test]
async fn register_requires_code_and_sends_polished_email() {
    let fake = CapturedSender::new();
    let app = mail_app(fake.clone()).await;

    // Missing code when MAIL_ENABLED=true -> 400 code_required.
    let missing = app
        .post(
            "/api/v1/auth/register",
            None,
            Some(json!({
                "email": "new.user@qq.com",
                "password": "password123",
                "device": device("device-new-01")
            })),
        )
        .await;
    assert_error(&missing, StatusCode::BAD_REQUEST, "code_required");

    // Send register code (email normalized); response contract & pending status.
    let sent = post_email_code(&app, "  New.User@QQ.COM ", "register").await;
    assert_eq!(sent.status, StatusCode::ACCEPTED, "{}", sent.body);
    assert_eq!(
        sent.body,
        json!({"sent": true, "expires_in": 600, "resend_after": 60})
    );
    assert_eq!(CODE_TTL_SECS, 600);
    let messages = fake.messages();
    assert_eq!(messages.len(), 1);
    let msg = &messages[0];
    assert_eq!(msg.to, "new.user@qq.com");
    assert_eq!(msg.subject, "【ZakChat】注册验证码");
    let code = extract_code(msg);
    assert_eq!(code.len(), 6);
    assert!(code.chars().all(|c| c.is_ascii_digit()));
    for body in [&msg.html, &msg.text] {
        assert!(body.contains(&code));
        assert!(body.contains("ZakChat"));
        assert!(body.contains("10 分钟内有效"));
        assert!(body.contains("请勿转告他人"));
        assert!(body.contains("如非本人操作，请忽略"));
        assert!(body.contains("send.imnzak.cn"));
        assert!(body.contains("ZakChat 团队"));
    }
    assert!(msg.html.contains("#3F6AE0"));
    assert!(msg.html.contains("#F4F6FB"));
    assert!(msg.html.contains("role=\"presentation\""));
    assert!(msg.html.contains("欢迎加入 ZakChat，完成邮箱验证"));
    assert!(msg.html.contains("注册"));

    // Plaintext code only in email; DB stores hash only.
    let row = app
        .state
        .repos
        .email_codes
        .find_latest_code("new.user@qq.com", EmailCodePurpose::Register)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.email, "new.user@qq.com");
    assert_eq!(row.code_hash, sha256_hex(&code));
    assert_ne!(row.code_hash, code);
    assert_eq!(row.expires_at - row.created_at, Duration::seconds(600));
    assert_eq!(row.attempts, 0);
    assert!(row.consumed_at.is_none());

    // Wrong code -> 400 code_invalid, does not create account.
    let bad = register_with_code(
        &app,
        "new.user@qq.com",
        Some("New User"),
        &wrong_code(&code),
        "device-new-02",
    )
    .await;
    assert_error(&bad, StatusCode::BAD_REQUEST, "code_invalid");

    // Correct code -> 201, consumed, then replay of same code is rejected.
    let ok = register_with_code(
        &app,
        "new.user@qq.com",
        Some("New User"),
        &code,
        "device-new-03",
    )
    .await;
    assert_eq!(ok.status, StatusCode::CREATED, "{}", ok.body);
    assert_eq!(ok.body["user"]["email"], "new.user@qq.com");
    assert_eq!(ok.body["user"]["profile_completed"], false);
    let replay = verify_email_code(
        &app.state,
        "new.user@qq.com",
        EmailCodePurpose::Register,
        &code,
    )
    .await
    .unwrap_err();
    assert_eq!(replay.code(), "code_invalid");
    let row = app
        .state
        .repos
        .email_codes
        .find_latest_code("new.user@qq.com", EmailCodePurpose::Register)
        .await
        .unwrap()
        .unwrap();
    assert!(row.consumed_at.is_some());

    // Registering/requesting code again for an existing email -> 409 email_taken.
    let dup_code = post_email_code(&app, "new.user@qq.com", "register").await;
    assert_error(&dup_code, StatusCode::CONFLICT, "email_taken");

    // Purpose/domain/format validation.
    let bad_purpose = post_email_code(&app, "x@gmail.com", "login").await;
    assert_error(
        &bad_purpose,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    assert_eq!(bad_purpose.body["error"]["details"]["field"], "purpose");
    let bad_domain = post_email_code(&app, "x@example.com", "register").await;
    assert_error(
        &bad_domain,
        StatusCode::BAD_REQUEST,
        "email_domain_not_allowed",
    );
    let bad_format = post_email_code(&app, "not-an-email", "register").await;
    assert_error(
        &bad_format,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    assert_eq!(bad_format.body["error"]["details"]["field"], "email");
    assert_eq!(fake.messages().len(), 1, "rejected requests must not send");
}

#[tokio::test]
async fn email_code_expiry_attempt_limit_cooldown_hourly_and_ip_limits() {
    let fake = CapturedSender::new();
    let app = mail_app(fake.clone()).await;
    let now = Utc::now();

    // Expired code -> code_expired.
    seed_code(
        &app,
        "expired@gmail.com",
        EmailCodePurpose::Register,
        "123456",
        now - Duration::minutes(11),
        now - Duration::seconds(1),
        0,
        None,
    )
    .await;
    let expired = register_with_code(
        &app,
        "expired@gmail.com",
        None,
        "123456",
        "device-expired-01",
    )
    .await;
    assert_error(&expired, StatusCode::BAD_REQUEST, "code_expired");

    // Five wrong attempts -> code_invalid each; sixth even with correct code -> too_many_attempts.
    let sent = post_email_code(&app, "attempts@gmail.com", "register").await;
    assert_eq!(sent.status, StatusCode::ACCEPTED, "{}", sent.body);
    let code = extract_code(&fake.messages().last().unwrap().clone());
    let wrong = wrong_code(&code);
    for i in 0..MAX_ATTEMPTS {
        let res = register_with_code(
            &app,
            "attempts@gmail.com",
            None,
            &wrong,
            &format!("device-attempts-{i:02}"),
        )
        .await;
        assert_error(&res, StatusCode::BAD_REQUEST, "code_invalid");
    }
    let row = app
        .state
        .repos
        .email_codes
        .find_latest_code("attempts@gmail.com", EmailCodePurpose::Register)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.attempts, MAX_ATTEMPTS);
    let locked = register_with_code(
        &app,
        "attempts@gmail.com",
        None,
        &code,
        "device-attempts-06",
    )
    .await;
    assert_error(&locked, StatusCode::BAD_REQUEST, "code_too_many_attempts");

    // Same email 60s cooldown -> 429 rate_limited with Retry-After + retry_after.
    let first = post_email_code(&app, "cooldown@gmail.com", "register").await;
    assert_eq!(first.status, StatusCode::ACCEPTED, "{}", first.body);
    let before_messages = fake.messages().len();
    let second = post_email_code(&app, "Cooldown@Gmail.com", "register").await;
    assert_error(&second, StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    let retry_after = second.body["error"]["details"]["retry_after"]
        .as_u64()
        .expect("details.retry_after");
    assert!((1..=60).contains(&retry_after), "retry_after={retry_after}");
    assert_eq!(
        second
            .headers
            .get("retry-after")
            .and_then(|v| v.to_str().ok()),
        Some(retry_after.to_string().as_str())
    );
    assert_eq!(
        fake.messages().len(),
        before_messages,
        "cooldown must not resend"
    );

    // Hourly limit: 10 previous codes (>60s old, within 1h) -> 429 for that email.
    for i in 0..10 {
        seed_code(
            &app,
            "hourly@gmail.com",
            if i % 2 == 0 {
                EmailCodePurpose::Register
            } else {
                EmailCodePurpose::ResetPassword
            },
            &format!("{:06}", i + 100000),
            now - Duration::seconds(100 + i as i64 * 10),
            now + Duration::minutes(5),
            0,
            None,
        )
        .await;
    }
    let hourly = post_email_code(&app, "hourly@gmail.com", "register").await;
    assert_error(&hourly, StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    assert!(
        hourly.body["error"]["details"]["retry_after"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert_eq!(fake.messages().len(), before_messages);

    // Per-IP hourly limit from X-Forwarded-For (30 rows from that IP).
    for i in 0..30 {
        seed_code(
            &app,
            &format!("ippool{}+{i}@gmail.com", i % 2),
            EmailCodePurpose::Register,
            &format!("{:06}", 200000 + i),
            now - Duration::seconds(120),
            now + Duration::minutes(5),
            0,
            Some("203.0.113.7"),
        )
        .await;
    }
    let ip_limited = post_with_headers(
        &app,
        "/api/v1/auth/email-code",
        json!({"email": "iptarget@gmail.com", "purpose": "register"}),
        &[("x-forwarded-for", "203.0.113.7, 10.0.0.1")],
    )
    .await;
    assert_error(&ip_limited, StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    assert_eq!(fake.messages().len(), before_messages);
}

#[tokio::test]
async fn password_reset_flow_rotates_password_and_revokes_sessions() {
    let fake = CapturedSender::new();
    let app = mail_app(fake.clone()).await;
    let now = Utc::now();
    let email = "reset@gmail.com";

    // Seed an already-old register code so the reset request below is not
    // blocked by the 60s cooldown.
    seed_code(
        &app,
        email,
        EmailCodePurpose::Register,
        "111111",
        now - Duration::seconds(120),
        now + Duration::seconds(600),
        0,
        None,
    )
    .await;
    let reg =
        register_with_code(&app, email, Some("Reset User"), "111111", "device-reset-01").await;
    assert_eq!(reg.status, StatusCode::CREATED, "{}", reg.body);
    let login = app
        .post(
            "/api/v1/auth/login",
            None,
            Some(json!({
                "email": email,
                "password": "password123",
                "device": device("device-reset-02")
            })),
        )
        .await;
    assert_eq!(login.status, StatusCode::OK, "{}", login.body);
    let old_refresh = login.str("refresh_token").to_string();

    // forgot_password sends a reset-themed polished email.
    let forgot = app
        .post(
            "/api/v1/auth/password/forgot",
            None,
            Some(json!({"email": "RESET@GMAIL.COM"})),
        )
        .await;
    assert_eq!(forgot.status, StatusCode::ACCEPTED, "{}", forgot.body);
    assert_eq!(
        forgot.body,
        json!({"sent": true, "expires_in": 600, "resend_after": 60})
    );
    let messages = fake.messages();
    assert_eq!(messages.len(), 1);
    let reset_msg = &messages[0];
    assert_eq!(reset_msg.to, email);
    assert_eq!(reset_msg.subject, "【ZakChat】重置密码验证码");
    assert!(reset_msg.html.contains("重置你的 ZakChat 密码"));
    assert!(reset_msg.html.contains("RESET PASSWORD"));
    assert!(reset_msg.html.contains("#3F6AE0"));
    assert!(reset_msg.html.contains("#F4F6FB"));
    let reset_code = extract_code(reset_msg);
    for body in [&reset_msg.html, &reset_msg.text] {
        assert!(body.contains(&reset_code));
        assert!(body.contains("10 分钟内有效"));
        assert!(body.contains("请勿转告他人"));
        assert!(body.contains("如非本人操作，请忽略"));
    }

    // Unknown emails get the identical 202 response but no email is sent;
    // repeated reset requests are rate-limited the same way (anti-enumeration).
    let unknown = app
        .post(
            "/api/v1/auth/password/forgot",
            None,
            Some(json!({"email": "nobody@gmail.com"})),
        )
        .await;
    assert_eq!(unknown.status, StatusCode::ACCEPTED, "{}", unknown.body);
    assert_eq!(
        unknown.body, forgot.body,
        "responses must be indistinguishable"
    );
    assert_eq!(fake.messages().len(), 1, "unknown email must not send");
    let unknown_again = post_email_code(&app, "nobody@gmail.com", "reset_password").await;
    assert_error(
        &unknown_again,
        StatusCode::TOO_MANY_REQUESTS,
        "rate_limited",
    );
    let known_again = post_email_code(&app, email, "reset_password").await;
    assert_error(&known_again, StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    assert_eq!(fake.messages().len(), 1);

    // Reset validation: wrong code / weak password.
    let weak = app
        .post(
            "/api/v1/auth/password/reset",
            None,
            Some(json!({"email": email, "code": reset_code, "new_password": "short"})),
        )
        .await;
    assert_error(&weak, StatusCode::UNPROCESSABLE_ENTITY, "validation_error");
    assert_eq!(weak.body["error"]["details"]["field"], "password");
    let wrong = app
        .post(
            "/api/v1/auth/password/reset",
            None,
            Some(json!({"email": email, "code": wrong_code(&reset_code), "new_password": "new-password-456"})),
        )
        .await;
    assert_error(&wrong, StatusCode::BAD_REQUEST, "code_invalid");

    // Correct code resets password (204), revokes all refresh tokens.
    let reset = app
        .post(
            "/api/v1/auth/password/reset",
            None,
            Some(json!({"email": email, "code": reset_code, "new_password": "new-password-456"})),
        )
        .await;
    assert_eq!(reset.status, StatusCode::NO_CONTENT, "{}", reset.body);

    let old_refresh_res = app
        .post(
            "/api/v1/auth/refresh",
            None,
            Some(json!({"refresh_token": old_refresh, "device_id": "device-reset-02"})),
        )
        .await;
    assert_error(
        &old_refresh_res,
        StatusCode::UNAUTHORIZED,
        "refresh_token_invalid",
    );
    let old_pw_login = app
        .post(
            "/api/v1/auth/login",
            None,
            Some(json!({"email": email, "password": "password123", "device": device("device-reset-03")})),
        )
        .await;
    assert_error(
        &old_pw_login,
        StatusCode::UNAUTHORIZED,
        "invalid_credentials",
    );
    let new_pw_login = app
        .post(
            "/api/v1/auth/login",
            None,
            Some(json!({"email": email, "password": "new-password-456", "device": device("device-reset-04")})),
        )
        .await;
    assert_eq!(new_pw_login.status, StatusCode::OK, "{}", new_pw_login.body);

    // Replaying the consumed reset code fails.
    let replay = app
        .post(
            "/api/v1/auth/password/reset",
            None,
            Some(json!({"email": email, "code": reset_code, "new_password": "third-password-789"})),
        )
        .await;
    assert_error(&replay, StatusCode::BAD_REQUEST, "code_invalid");

    // Unknown email reset -> generic code_invalid (no account enumeration).
    let unknown_reset = app
        .post(
            "/api/v1/auth/password/reset",
            None,
            Some(json!({"email": "nobody@gmail.com", "code": "123456", "new_password": "new-password-456"})),
        )
        .await;
    assert_error(&unknown_reset, StatusCode::BAD_REQUEST, "code_invalid");
}

#[tokio::test]
async fn mail_disabled_and_mail_errors_are_explicit() {
    // Default test config: MAIL_ENABLED=false -> /email-code 503 mail_disabled,
    // legacy register without code still works.
    let app = test_app().await;
    let disabled = post_email_code(&app, "legacy@gmail.com", "register").await;
    assert_error(&disabled, StatusCode::SERVICE_UNAVAILABLE, "mail_disabled");
    let reg = app
        .post(
            "/api/v1/auth/register",
            None,
            Some(json!({
                "email": "legacy@gmail.com",
                "password": "password123",
                "device": device("device-legacy-01")
            })),
        )
        .await;
    assert_eq!(reg.status, StatusCode::CREATED, "{}", reg.body);
    assert_eq!(reg.body["user"]["email"], "legacy@gmail.com");

    // MAIL_ENABLED=true without RESEND_API_KEY -> explicit mail_not_configured.
    let mut config = Config::for_tests();
    config.mail_enabled = true;
    config.resend_api_key = None;
    let sender = build_email_sender(&config);
    let app = build_test_app_with_email(config, Arc::new(StubReplyEngine), sender).await;
    let no_key = post_email_code(&app, "nokey@gmail.com", "register").await;
    assert_error(
        &no_key,
        StatusCode::SERVICE_UNAVAILABLE,
        "mail_not_configured",
    );

    // Sender failure -> 503 mail_send_failed, no API key leaked.
    let failing = CapturedSender::failing();
    let app = mail_app(failing.clone()).await;
    let failed = post_email_code(&app, "fail@gmail.com", "register").await;
    assert_error(&failed, StatusCode::SERVICE_UNAVAILABLE, "mail_send_failed");
    assert!(failing.messages().is_empty());
    let body = failed.body.to_string();
    assert!(!body.contains("re_test_env_key_never_logged"));
}

#[derive(Clone)]
struct MockResendCtx {
    captured: Arc<Mutex<Vec<(String, String, Value)>>>,
    status: u16,
}

async fn spawn_mock_resend(status: u16) -> (String, Arc<Mutex<Vec<(String, String, Value)>>>) {
    use axum::extract::State;
    use axum::http::{HeaderMap, StatusCode as AxumStatus};
    use axum::routing::post;
    use axum::{Json, Router};

    async fn capture(
        State(ctx): State<MockResendCtx>,
        headers: HeaderMap,
        Json(body): Json<Value>,
    ) -> (AxumStatus, Json<Value>) {
        let auth = headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_string();
        let content_type = headers
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_string();
        ctx.captured
            .lock()
            .unwrap()
            .push((auth, content_type, body));
        (
            AxumStatus::from_u16(ctx.status).unwrap_or(AxumStatus::OK),
            Json(json!({"id": "email_mock_1"})),
        )
    }

    let captured = Arc::new(Mutex::new(Vec::new()));
    let app = Router::new()
        .route("/emails", post(capture))
        .with_state(MockResendCtx {
            captured: captured.clone(),
            status,
        });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}/emails"), captured)
}

#[tokio::test]
async fn resend_http_contract_uses_env_key_and_from_header_with_code_in_html() {
    let (endpoint, captured) = spawn_mock_resend(200).await;
    let vars: HashMap<String, String> = [
        (
            "DATABASE_URL",
            "postgres://zakchat:zakchat@localhost:5432/zakchat",
        ),
        ("JWT_SECRET", "0123456789abcdef0123456789abcdef"),
        ("MAIL_ENABLED", "true"),
        ("RESEND_API_KEY", "re_env_secret_key"),
        ("MAIL_FROM", "ZakChat <no-reply@send.imnzak.cn>"),
        ("RESEND_API_URL", endpoint.as_str()),
        ("SANDBOX_RUNNER", "stub"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    let config = Config::from_map(&vars).unwrap();
    assert!(config.mail_enabled);
    assert_eq!(config.resend_api_key.as_deref(), Some("re_env_secret_key"));
    assert_eq!(config.mail_from, "ZakChat <no-reply@send.imnzak.cn>");
    assert_eq!(config.resend_api_url, endpoint);
    let sender = build_email_sender(&config);
    let app = build_test_app_with_email(config, Arc::new(StubReplyEngine), sender).await;

    let sent = post_email_code(&app, "Mock.User@Gmail.com", "register").await;
    assert_eq!(sent.status, StatusCode::ACCEPTED, "{}", sent.body);
    let requests = captured.lock().unwrap().clone();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].0, "Bearer re_env_secret_key");
    assert!(requests[0].1.contains("application/json"));
    let body = &requests[0].2;
    assert_eq!(body["from"], "ZakChat <no-reply@send.imnzak.cn>");
    assert_eq!(body["to"], "mock.user@gmail.com");
    assert_eq!(body["subject"], "【ZakChat】注册验证码");
    let html = body["html"].as_str().unwrap();
    let text = body["text"].as_str().unwrap();
    let code = text
        .split(|c: char| !c.is_ascii_digit())
        .find(|p| p.len() == 6)
        .expect("code in text")
        .to_string();
    assert!(html.contains(&code));
    assert!(html.contains("ZakChat"));
    assert!(html.contains("#3F6AE0"));
    assert!(html.contains("#F4F6FB"));
    assert!(html.contains("10 分钟内有效"));
    assert!(html.contains("请勿转告他人"));
    assert!(html.contains("如非本人操作，请忽略"));
    assert!(html.contains("send.imnzak.cn"));
    assert!(
        !body.to_string().contains("re_env_secret_key"),
        "API key must only be sent in Authorization header"
    );

    // The emailed code registers successfully through the same app.
    let reg = register_with_code(
        &app,
        "mock.user@gmail.com",
        Some("Mock User"),
        &code,
        "device-mock-01",
    )
    .await;
    assert_eq!(reg.status, StatusCode::CREATED, "{}", reg.body);

    // Upstream rejection maps to 503 mail_send_failed without leaking the key.
    let (bad_endpoint, _bad_captured) = spawn_mock_resend(500).await;
    let mut bad_config = mail_config();
    bad_config.resend_api_url = bad_endpoint;
    let sender = build_email_sender(&bad_config);
    let bad_app = build_test_app_with_email(bad_config, Arc::new(StubReplyEngine), sender).await;
    let failed = post_email_code(&bad_app, "upstreamfail@gmail.com", "register").await;
    assert_error(&failed, StatusCode::SERVICE_UNAVAILABLE, "mail_send_failed");
    assert!(!failed
        .body
        .to_string()
        .contains("re_test_env_key_never_logged"));
}
