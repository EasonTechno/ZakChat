//! Transactional email delivery via Resend (`POST https://api.resend.com/emails`).
//!
//! Secrets (`RESEND_API_KEY`) stay in process configuration only and are never
//! logged or persisted. Tests inject a fake [`EmailSender`] or point
//! `RESEND_API_URL` at a local mock server.

use std::time::Duration;

use async_trait::async_trait;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::config::Config;
use crate::models::email_code::EmailCodePurpose;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EmailMessage {
    pub to: String,
    pub subject: String,
    pub html: String,
    pub text: String,
}

#[derive(Debug, thiserror::Error)]
pub enum EmailSendError {
    #[error("mail delivery is not configured: {0}")]
    NotConfigured(String),
    #[error("mail transport error: {0}")]
    Transport(String),
    #[error("mail provider rejected request (HTTP {status}): {message}")]
    Rejected { status: u16, message: String },
}

#[async_trait]
pub trait EmailSender: Send + Sync {
    async fn send(&self, message: &EmailMessage) -> Result<(), EmailSendError>;
}

/// Builds the polished Chinese verification-code email (HTML + plain-text
/// fallback, table layout + inline CSS compatible with QQ Mail / Gmail /
/// Outlook — no external images, SVG or JS).
///
/// Two themes share the ZakChat brand (`#3F6AE0` on `#F4F6FB`, white rounded
/// card): registration vs password reset.
pub fn verification_email(
    to: &str,
    purpose: EmailCodePurpose,
    code: &str,
    ttl_minutes: u64,
) -> EmailMessage {
    let (subject, eyebrow, title, intro, preheader, text_title, text_intro) = match purpose {
        EmailCodePurpose::Register => (
            "【ZakChat】注册验证码",
            "CREATE ACCOUNT",
            "欢迎加入 ZakChat，完成邮箱验证",
            "你正在注册 ZakChat 账号。请在注册页面输入下方的 6 位验证码，完成邮箱验证后即可开始聊天。",
            format!("ZakChat 注册验证码 {code}，{ttl_minutes} 分钟内有效"),
            "欢迎加入 ZakChat，完成邮箱验证",
            "你正在注册 ZakChat 账号。请在注册页面输入下方的 6 位验证码，完成邮箱验证后即可开始聊天。",
        ),
        EmailCodePurpose::ResetPassword => (
            "【ZakChat】重置密码验证码",
            "RESET PASSWORD",
            "重置你的 ZakChat 密码",
            "我们收到了重置 ZakChat 账号密码的请求。请在重置页面输入下方的 6 位验证码继续操作，完成后旧密码将立即失效。",
            format!("ZakChat 重置密码验证码 {code}，{ttl_minutes} 分钟内有效"),
            "重置你的 ZakChat 密码",
            "我们收到了重置 ZakChat 账号密码的请求。请在重置页面输入下方的 6 位验证码继续操作，完成后旧密码将立即失效。",
        ),
    };
    let html = format!(
        r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>{subject}</title>
</head>
<body style="margin:0;padding:0;background-color:#F4F6FB;color:#1F2937;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,'Helvetica Neue',Arial,'PingFang SC','Microsoft YaHei',sans-serif;">
  <span style="display:none;font-size:1px;line-height:1px;max-height:0;max-width:0;opacity:0;overflow:hidden;mso-hide:all;">{preheader}</span>
  <table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="width:100%;background-color:#F4F6FB;padding:36px 12px;">
    <tr>
      <td align="center">
        <table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="width:100%;max-width:580px;background-color:#FFFFFF;border-radius:16px;overflow:hidden;border:1px solid #E6ECF8;">
          <tr>
            <td style="background-color:#3F6AE0;padding:18px 32px;line-height:1.4;">
              <span style="display:inline-block;background-color:#FFFFFF;color:#3F6AE0;font-size:18px;font-weight:700;letter-spacing:0.4px;padding:6px 13px;border-radius:999px;">ZakChat</span>
              <span style="display:inline-block;color:#DCE6FF;font-size:12px;font-weight:500;margin-left:10px;vertical-align:middle;letter-spacing:0.6px;">让每一次对话都更真实</span>
            </td>
          </tr>
          <tr>
            <td style="padding:32px 32px 6px 32px;">
              <div style="font-size:12px;line-height:1.4;font-weight:700;letter-spacing:1.6px;color:#3F6AE0;margin-bottom:10px;">{eyebrow}</div>
              <h1 style="margin:0 0 14px 0;font-size:24px;line-height:1.35;font-weight:700;color:#111827;">{title}</h1>
              <p style="margin:0 0 24px 0;font-size:15px;line-height:1.75;color:#4B5563;">{intro}</p>
            </td>
          </tr>
          <tr>
            <td align="center" style="padding:0 32px;">
              <table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="width:100%;background-color:#EEF3FF;border:1px solid #D6E2FF;border-radius:14px;">
                <tr>
                  <td align="center" style="padding:22px 16px 20px 16px;">
                    <div style="font-size:12px;line-height:1.4;font-weight:600;letter-spacing:1.2px;color:#3F6AE0;margin-bottom:8px;">6 位验证码</div>
                    <div style="font-family:'SFMono-Regular',Consolas,'Liberation Mono',Menlo,'Courier New',monospace;font-size:38px;line-height:1.2;font-weight:700;letter-spacing:8px;color:#1D3FA8;mso-line-height-rule:exactly;">{code}</div>
                  </td>
                </tr>
              </table>
            </td>
          </tr>
          <tr>
            <td style="padding:24px 32px 6px 32px;">
              <table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="width:100%;">
                <tr>
                  <td style="padding:0 0 8px 0;font-size:13px;line-height:1.7;color:#4B5563;">• 验证码 <strong style="color:#111827;">{ttl_minutes} 分钟内有效</strong>，且仅可使用一次。</td>
                </tr>
                <tr>
                  <td style="padding:0 0 8px 0;font-size:13px;line-height:1.7;color:#4B5563;">• 请勿转告他人或泄露给任何人；ZakChat 工作人员不会向你索要验证码。</td>
                </tr>
                <tr>
                  <td style="padding:0 0 4px 0;font-size:13px;line-height:1.7;color:#4B5563;">• 如非本人操作，请忽略本邮件，你的账号不会受到影响。</td>
                </tr>
              </table>
            </td>
          </tr>
          <tr>
            <td style="padding:22px 32px 30px 32px;">
              <div style="border-top:1px solid #E5E7EB;padding-top:16px;font-size:12px;line-height:1.8;color:#9CA3AF;">
                此邮件由系统自动发送，请勿直接回复。<br>
                发件域名：send.imnzak.cn · ZakChat 团队
              </div>
            </td>
          </tr>
        </table>
      </td>
    </tr>
  </table>
</body>
</html>"#
    );
    let text = format!(
        "ZakChat\n========================================\n[{eyebrow}]\n{text_title}\n\n{text_intro}\n\n    {code}\n\n• 验证码 {ttl_minutes} 分钟内有效，且仅可使用一次。\n• 请勿转告他人或泄露给任何人；ZakChat 工作人员不会向你索要验证码。\n• 如非本人操作，请忽略本邮件，你的账号不会受到影响。\n\n----------------------------------------\n此邮件由系统自动发送，请勿直接回复。\n发件域名：send.imnzak.cn · ZakChat 团队\n"
    );
    EmailMessage {
        to: to.to_string(),
        subject: subject.to_string(),
        html,
        text,
    }
}

/// Real Resend HTTP sender.
pub struct ResendEmailSender {
    http: reqwest::Client,
    api_key: Option<String>,
    from: String,
    endpoint: String,
}

impl std::fmt::Debug for ResendEmailSender {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResendEmailSender")
            .field("api_key_configured", &self.api_key.is_some())
            .field("from", &self.from)
            .field("endpoint", &self.endpoint)
            .finish()
    }
}

impl ResendEmailSender {
    pub fn from_config(config: &Config) -> Self {
        Self::new(
            config.resend_api_key.clone(),
            config.mail_from.clone(),
            config.resend_api_url.clone(),
        )
    }

    pub fn new(
        api_key: Option<String>,
        from: impl Into<String>,
        endpoint: impl Into<String>,
    ) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            http,
            api_key: api_key.filter(|k| !k.trim().is_empty()),
            from: from.into(),
            endpoint: endpoint.into(),
        }
    }
}

#[async_trait]
impl EmailSender for ResendEmailSender {
    async fn send(&self, message: &EmailMessage) -> Result<(), EmailSendError> {
        let Some(api_key) = self.api_key.as_deref() else {
            return Err(EmailSendError::NotConfigured(
                "RESEND_API_KEY is not configured".to_string(),
            ));
        };
        let payload = json!({
            "from": self.from,
            "to": message.to,
            "subject": message.subject,
            "html": message.html,
            "text": message.text,
        });
        let resp = self
            .http
            .post(&self.endpoint)
            .header(AUTHORIZATION, format!("Bearer {api_key}"))
            .header(CONTENT_TYPE, "application/json")
            .json(&payload)
            .send()
            .await
            .map_err(|e| {
                if e.is_timeout() {
                    EmailSendError::Transport("request timed out".to_string())
                } else {
                    EmailSendError::Transport(e.to_string())
                }
            })?;
        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            let snippet: String = text.chars().take(300).collect();
            return Err(EmailSendError::Rejected {
                status: status.as_u16(),
                message: snippet,
            });
        }
        Ok(())
    }
}

/// Default runtime sender: Resend HTTP client reading `RESEND_API_KEY`,
/// `MAIL_FROM`, `RESEND_API_URL` from [`Config`] (env in production).
pub fn build_email_sender(config: &Config) -> std::sync::Arc<dyn EmailSender> {
    std::sync::Arc::new(ResendEmailSender::from_config(config))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn verification_templates_cover_brand_themes_code_ttl_and_footer() {
        let register = verification_email("a@qq.com", EmailCodePurpose::Register, "012345", 10);
        assert_eq!(register.to, "a@qq.com");
        assert_eq!(register.subject, "【ZakChat】注册验证码");
        for body in [&register.html, &register.text] {
            assert!(body.contains("ZakChat"));
            assert!(body.contains("012345"));
            assert!(body.contains("10 分钟内有效"));
            assert!(body.contains("请勿转告他人"));
            assert!(body.contains("如非本人操作，请忽略"));
            assert!(body.contains("send.imnzak.cn"));
            assert!(body.contains("ZakChat 团队"));
        }
        assert!(register.html.contains("欢迎加入 ZakChat，完成邮箱验证"));
        assert!(register.html.contains("CREATE ACCOUNT"));
        assert!(register.html.contains("#3F6AE0"));
        assert!(register.html.contains("#F4F6FB"));
        assert!(register.html.contains("border-radius:14px"));
        assert!(register.html.contains("role=\"presentation\""));
        assert!(register.html.contains("display:none"));
        assert!(register.html.contains("自动发送"));
        assert!(!register.html.contains("<script"));
        assert!(!register.html.contains("<svg"));
        assert!(!register.html.contains("http://"));
        assert!(!register.html.contains("https://"));

        let reset = verification_email("b@163.com", EmailCodePurpose::ResetPassword, "654321", 10);
        assert_eq!(reset.subject, "【ZakChat】重置密码验证码");
        assert!(reset.html.contains("重置你的 ZakChat 密码"));
        assert!(reset.html.contains("RESET PASSWORD"));
        assert!(reset.html.contains("654321"));
        assert!(reset.text.contains("重置你的 ZakChat 密码"));
        assert!(reset.text.contains("654321"));
        assert_ne!(register.html, reset.html);
        assert_ne!(register.subject, reset.subject);
    }

    #[derive(Clone, Default)]
    struct MockState {
        requests: Arc<Mutex<Vec<(String, String, serde_json::Value)>>>,
        status: u16,
        body: String,
    }

    async fn run_mock(state: MockState) -> (String, tokio::task::JoinHandle<()>) {
        use axum::extract::State;
        use axum::http::{HeaderMap, StatusCode};
        use axum::routing::post;
        use axum::{Json, Router};

        async fn capture(
            State(state): State<MockState>,
            headers: HeaderMap,
            Json(body): Json<serde_json::Value>,
        ) -> (StatusCode, Json<serde_json::Value>) {
            let auth = headers
                .get(AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .to_string();
            let ct = headers
                .get(CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .to_string();
            state.requests.lock().unwrap().push((auth, ct, body));
            let status = StatusCode::from_u16(state.status).unwrap_or(StatusCode::OK);
            let body: serde_json::Value =
                serde_json::from_str(&state.body).unwrap_or_else(|_| json!({}));
            (status, Json(body))
        }

        let app = Router::new()
            .route("/emails", post(capture))
            .with_state(state);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        (format!("http://{addr}/emails"), handle)
    }

    #[tokio::test]
    async fn resend_sender_posts_exact_contract_with_bearer_key() {
        let state = MockState {
            status: 200,
            body: r#"{"id":"email_123"}"#.to_string(),
            ..Default::default()
        };
        let (endpoint, handle) = run_mock(state.clone()).await;
        let sender = ResendEmailSender::new(
            Some("re_test_secret_key".to_string()),
            "ZakChat <no-reply@send.imnzak.cn>",
            endpoint,
        );
        let message = verification_email("user@qq.com", EmailCodePurpose::Register, "123456", 10);
        sender.send(&message).await.unwrap();
        handle.abort();
        let requests = state.requests.lock().unwrap().clone();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].0, "Bearer re_test_secret_key");
        assert_eq!(requests[0].1, "application/json");
        let body = &requests[0].2;
        assert_eq!(body["from"], "ZakChat <no-reply@send.imnzak.cn>");
        assert_eq!(body["to"], "user@qq.com");
        assert!(body["subject"].as_str().unwrap().contains("注册验证码"));
        assert!(body["html"].as_str().unwrap().contains("123456"));
        assert!(body["text"].as_str().unwrap().contains("123456"));
        assert!(body["html"].as_str().unwrap().contains("10 分钟"));
        assert!(body["html"].as_str().unwrap().contains("忽略"));
    }

    #[tokio::test]
    async fn resend_sender_reports_not_configured_and_upstream_errors() {
        let sender = ResendEmailSender::new(None, "ZakChat <x@y>", "http://127.0.0.1:1/emails");
        let message = verification_email("u@qq.com", EmailCodePurpose::Register, "111111", 10);
        let err = sender.send(&message).await.unwrap_err();
        assert!(matches!(err, EmailSendError::NotConfigured(_)));

        let state = MockState {
            status: 422,
            body: r#"{"message":"invalid API key"}"#.to_string(),
            ..Default::default()
        };
        let (endpoint, handle) = run_mock(state).await;
        let sender =
            ResendEmailSender::new(Some("re_bad_key".to_string()), "ZakChat <x@y>", endpoint);
        let err = sender.send(&message).await.unwrap_err();
        match err {
            EmailSendError::Rejected { status, message } => {
                assert_eq!(status, 422);
                assert!(message.contains("invalid API key"));
                assert!(!message.contains("re_bad_key"));
            }
            other => panic!("unexpected error: {other}"),
        }
        handle.abort();
    }
}
