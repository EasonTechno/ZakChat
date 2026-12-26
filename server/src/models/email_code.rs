use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "email_code_purpose", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum EmailCodePurpose {
    Register,
    ResetPassword,
}

impl EmailCodePurpose {
    pub fn as_str(&self) -> &'static str {
        match self {
            EmailCodePurpose::Register => "register",
            EmailCodePurpose::ResetPassword => "reset_password",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "register" => Some(EmailCodePurpose::Register),
            "reset_password" => Some(EmailCodePurpose::ResetPassword),
            _ => None,
        }
    }
}

/// Row of `email_codes`: 6-digit verification codes, hash-only storage.
#[derive(Debug, Clone, FromRow)]
pub struct EmailCode {
    pub id: Uuid,
    pub email: String,
    pub purpose: EmailCodePurpose,
    pub code_hash: String,
    pub expires_at: DateTime<Utc>,
    pub attempts: i32,
    pub consumed_at: Option<DateTime<Utc>>,
    pub ip: Option<String>,
    pub created_at: DateTime<Utc>,
}
