//! Unified error envelope per `docs/openapi.yaml`:
//! `{"error":{"code":"...","message":"...","details":{...},"request_id":"req_..."}}`.
//! Every 4xx/5xx response carries `X-Request-Id` matching `error.request_id`.

use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;
use serde_json::{json, Map, Value};

pub type AppResult<T> = Result<T, AppError>;

tokio::task_local! {
    static REQUEST_ID: String;
}

/// Runs a future with the request id available to `AppError::into_response`.
pub async fn with_request_id<F: std::future::Future>(id: String, fut: F) -> F::Output {
    REQUEST_ID.scope(id, fut).await
}

pub fn current_request_id() -> String {
    REQUEST_ID
        .try_with(|id| id.clone())
        .unwrap_or_else(|_| "req_unknown".to_string())
}

#[derive(Debug, Clone, Serialize)]
pub struct ErrorBody {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<Map<String, Value>>,
    pub request_id: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ErrorEnvelope {
    pub error: ErrorBody,
}

#[derive(Debug)]
pub enum AppError {
    BadRequest {
        message: String,
    },
    /// HTTP 400 with a stable contract error code (e.g. `email_domain_not_allowed`).
    BadRequestCode {
        code: &'static str,
        message: String,
    },
    Validation {
        message: String,
        details: Map<String, Value>,
    },
    Unauthorized {
        code: &'static str,
        message: String,
    },
    Forbidden {
        code: &'static str,
        message: String,
        details: Option<Map<String, Value>>,
    },
    NotFound {
        message: String,
    },
    Conflict {
        code: &'static str,
        message: String,
        details: Option<Map<String, Value>>,
    },
    PayloadTooLarge {
        code: &'static str,
        message: String,
    },
    Unavailable {
        code: &'static str,
        message: String,
    },
    TooManyRequests {
        code: &'static str,
        message: String,
        retry_after: u64,
    },
    Internal(anyhow::Error),
}

impl AppError {
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::BadRequest {
            message: message.into(),
        }
    }

    pub fn bad_request_code(code: &'static str, message: impl Into<String>) -> Self {
        Self::BadRequestCode {
            code,
            message: message.into(),
        }
    }

    pub fn validation(field: &'static str, message: impl Into<String>) -> Self {
        let mut details = Map::new();
        details.insert("field".to_string(), json!(field));
        Self::Validation {
            message: message.into(),
            details,
        }
    }

    pub fn validation_reason(
        field: &'static str,
        message: impl Into<String>,
        reason: &'static str,
    ) -> Self {
        let mut details = Map::new();
        details.insert("field".to_string(), json!(field));
        details.insert("reason".to_string(), json!(reason));
        Self::Validation {
            message: message.into(),
            details,
        }
    }

    pub fn validation_details(message: impl Into<String>, details: Map<String, Value>) -> Self {
        Self::Validation {
            message: message.into(),
            details,
        }
    }

    pub fn unauthorized() -> Self {
        Self::Unauthorized {
            code: "unauthorized",
            message: "authentication is required".into(),
        }
    }

    pub fn unauthorized_code(code: &'static str, message: impl Into<String>) -> Self {
        Self::Unauthorized {
            code,
            message: message.into(),
        }
    }

    pub fn forbidden(code: &'static str, message: impl Into<String>) -> Self {
        Self::Forbidden {
            code,
            message: message.into(),
            details: None,
        }
    }

    pub fn forbidden_details(
        code: &'static str,
        message: impl Into<String>,
        details: Map<String, Value>,
    ) -> Self {
        Self::Forbidden {
            code,
            message: message.into(),
            details: Some(details),
        }
    }

    pub fn not_virtual_owner(contact_id: uuid::Uuid) -> Self {
        let mut details = Map::new();
        details.insert("contact_id".to_string(), json!(contact_id));
        Self::Forbidden {
            code: "not_virtual_owner",
            message: "只有虚拟联系人的创建者可以执行该操作".into(),
            details: Some(details),
        }
    }

    pub fn elite_required() -> Self {
        Self::forbidden("elite_required", "只有 Elite 用户可以创建虚拟联系人")
    }

    pub fn not_found() -> Self {
        Self::NotFound {
            message: "resource not found or not visible".into(),
        }
    }

    pub fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        Self::Conflict {
            code,
            message: message.into(),
            details: None,
        }
    }

    pub fn payload_too_large(message: impl Into<String>) -> Self {
        Self::PayloadTooLarge {
            code: "payload_too_large",
            message: message.into(),
        }
    }

    pub fn too_many_attachments(message: impl Into<String>) -> Self {
        Self::PayloadTooLarge {
            code: "too_many_attachments",
            message: message.into(),
        }
    }

    pub fn sandbox_unavailable(message: impl Into<String>) -> Self {
        Self::Unavailable {
            code: "sandbox_unavailable",
            message: message.into(),
        }
    }

    pub fn unavailable_code(code: &'static str, message: impl Into<String>) -> Self {
        Self::Unavailable {
            code,
            message: message.into(),
        }
    }

    /// HTTP 429 with `Retry-After` header and `details.retry_after` (seconds).
    pub fn rate_limited(retry_after: u64, message: impl Into<String>) -> Self {
        Self::TooManyRequests {
            code: "rate_limited",
            message: message.into(),
            retry_after: retry_after.max(1),
        }
    }

    pub fn internal(error: impl Into<anyhow::Error>) -> Self {
        Self::Internal(error.into())
    }

    pub fn status(&self) -> StatusCode {
        match self {
            AppError::BadRequest { .. } | AppError::BadRequestCode { .. } => {
                StatusCode::BAD_REQUEST
            }
            AppError::Validation { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            AppError::Unauthorized { .. } => StatusCode::UNAUTHORIZED,
            AppError::Forbidden { .. } => StatusCode::FORBIDDEN,
            AppError::NotFound { .. } => StatusCode::NOT_FOUND,
            AppError::Conflict { .. } => StatusCode::CONFLICT,
            AppError::PayloadTooLarge { .. } => StatusCode::PAYLOAD_TOO_LARGE,
            AppError::Unavailable { .. } => StatusCode::SERVICE_UNAVAILABLE,
            AppError::TooManyRequests { .. } => StatusCode::TOO_MANY_REQUESTS,
            AppError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            AppError::BadRequest { .. } => "bad_request",
            AppError::BadRequestCode { code, .. } => code,
            AppError::Validation { .. } => "validation_error",
            AppError::Unauthorized { code, .. } => code,
            AppError::Forbidden { code, .. } => code,
            AppError::NotFound { .. } => "not_found",
            AppError::Conflict { code, .. } => code,
            AppError::PayloadTooLarge { code, .. } => code,
            AppError::Unavailable { code, .. } => code,
            AppError::TooManyRequests { code, .. } => code,
            AppError::Internal(_) => "internal_error",
        }
    }

    pub fn body(&self, request_id: String) -> ErrorEnvelope {
        let (code, message, details) = match self {
            AppError::BadRequest { message } => ("bad_request".to_string(), message.clone(), None),
            AppError::BadRequestCode { code, message } => (code.to_string(), message.clone(), None),
            AppError::Validation { message, details } => (
                "validation_error".to_string(),
                message.clone(),
                Some(details.clone()),
            ),
            AppError::Unauthorized { code, message } => (code.to_string(), message.clone(), None),
            AppError::Forbidden {
                code,
                message,
                details,
            } => (code.to_string(), message.clone(), details.clone()),
            AppError::NotFound { message } => ("not_found".to_string(), message.clone(), None),
            AppError::Conflict {
                code,
                message,
                details,
            } => (code.to_string(), message.clone(), details.clone()),
            AppError::PayloadTooLarge { code, message } => {
                (code.to_string(), message.clone(), None)
            }
            AppError::Unavailable { code, message } => (code.to_string(), message.clone(), None),
            AppError::TooManyRequests {
                code,
                message,
                retry_after,
            } => {
                let mut details = Map::new();
                details.insert("retry_after".to_string(), json!(retry_after));
                (code.to_string(), message.clone(), Some(details))
            }
            AppError::Internal(_) => (
                "internal_error".to_string(),
                "internal server error".to_string(),
                None,
            ),
        };
        ErrorEnvelope {
            error: ErrorBody {
                code,
                message,
                details,
                request_id,
            },
        }
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AppError::Internal(err) => write!(f, "internal error: {err:#}"),
            other => write!(
                f,
                "{} ({})",
                other.body(String::new()).error.message,
                other.code()
            ),
        }
    }
}

impl std::error::Error for AppError {}

impl From<anyhow::Error> for AppError {
    fn from(value: anyhow::Error) -> Self {
        AppError::Internal(value)
    }
}

impl From<sqlx::Error> for AppError {
    fn from(value: sqlx::Error) -> Self {
        AppError::Internal(anyhow::Error::new(value))
    }
}

impl From<serde_json::Error> for AppError {
    fn from(value: serde_json::Error) -> Self {
        AppError::Internal(anyhow::Error::new(value))
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = self.status();
        if let AppError::Internal(err) = &self {
            tracing::error!(error = %format!("{err:#}"), "request failed with internal error");
        }
        let request_id = current_request_id();
        let retry_after = match &self {
            AppError::TooManyRequests { retry_after, .. } => Some(*retry_after),
            _ => None,
        };
        let mut response = (status, Json(self.body(request_id.clone()))).into_response();
        if let Ok(value) = HeaderValue::from_str(&request_id) {
            response.headers_mut().insert("x-request-id", value);
        }
        if let Some(secs) = retry_after {
            if let Ok(value) = HeaderValue::from_str(&secs.to_string()) {
                response.headers_mut().insert("retry-after", value);
            }
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn not_virtual_owner_is_403_with_contract_code_and_details() {
        let contact_id = uuid::Uuid::new_v4();
        let err = AppError::not_virtual_owner(contact_id);
        assert_eq!(err.status(), StatusCode::FORBIDDEN);
        let envelope = err.body("req_test".into());
        assert_eq!(envelope.error.code, "not_virtual_owner");
        assert_eq!(
            envelope.error.details.unwrap()["contact_id"],
            json!(contact_id)
        );
        assert_eq!(envelope.error.request_id, "req_test");
    }

    #[test]
    fn validation_error_carries_field_details() {
        let err = AppError::validation("username", "username must be 3-32 characters");
        assert_eq!(err.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let envelope = err.body("req_1".into());
        assert_eq!(envelope.error.code, "validation_error");
        assert_eq!(envelope.error.details.unwrap()["field"], json!("username"));
    }

    #[test]
    fn internal_error_does_not_leak_details() {
        let err = AppError::internal(anyhow::anyhow!("password=hunter2 connection refused"));
        assert_eq!(err.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let envelope = err.body("req_2".into());
        assert_eq!(envelope.error.code, "internal_error");
        assert_eq!(envelope.error.message, "internal server error");
        assert!(!serde_json::to_string(&envelope)
            .unwrap()
            .contains("hunter2"));
    }

    #[test]
    fn error_codes_map_to_contract_statuses() {
        assert_eq!(AppError::bad_request("x").status(), StatusCode::BAD_REQUEST);
        assert_eq!(AppError::elite_required().status(), StatusCode::FORBIDDEN);
        assert_eq!(
            AppError::too_many_attachments("too many").status(),
            StatusCode::PAYLOAD_TOO_LARGE
        );
        assert_eq!(
            AppError::sandbox_unavailable("offline").status(),
            StatusCode::SERVICE_UNAVAILABLE
        );
        assert_eq!(AppError::not_found().status(), StatusCode::NOT_FOUND);
    }
}
