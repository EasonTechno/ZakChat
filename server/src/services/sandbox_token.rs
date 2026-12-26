//! Short-lived `SANDBOX_TOKEN` JWTs shared between Rust and `sandbox-gateway`.
//!
//! Claims: `sub` = virtual contact id, `run_id`, `aud = "sandbox-gateway"`,
//! `typ = "sandbox"`, `allow_tools`, `tools`, `net_allow` (per-contact extra
//! domains), `iat`, `exp` (<= 15 minutes). The token is injected per `exec`
//! (never persisted in the container environment) and is the only credential
//! the sandbox process holds; model API keys / DB / Redis secrets stay in the
//! host gateway.

use chrono::{DateTime, Duration, Utc};
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{AppError, AppResult};

pub const SANDBOX_AUDIENCE: &str = "sandbox-gateway";
pub const SANDBOX_TOKEN_TYPE: &str = "sandbox";
pub const MAX_SANDBOX_TOKEN_TTL_SECS: i64 = 900;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SandboxClaims {
    pub sub: Uuid,
    pub run_id: Uuid,
    pub aud: String,
    pub typ: String,
    pub allow_tools: bool,
    pub tools: Vec<String>,
    /// Per-contact extra allowlist domains (global `SANDBOX_NET_ALLOW` lives in
    /// the gateway config, not in the token).
    pub net_allow: Vec<String>,
    pub iat: usize,
    pub exp: usize,
}

#[derive(Clone)]
pub struct SandboxJwtService {
    encoding: EncodingKey,
    decoding: DecodingKey,
    ttl_secs: i64,
}

impl std::fmt::Debug for SandboxJwtService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SandboxJwtService")
            .field("ttl_secs", &self.ttl_secs)
            .finish()
    }
}

impl SandboxJwtService {
    pub fn new(secret: &str, ttl_secs: i64) -> Self {
        let ttl = ttl_secs.clamp(1, MAX_SANDBOX_TOKEN_TTL_SECS);
        Self {
            encoding: EncodingKey::from_secret(secret.as_bytes()),
            decoding: DecodingKey::from_secret(secret.as_bytes()),
            ttl_secs: ttl,
        }
    }

    pub fn ttl_secs(&self) -> i64 {
        self.ttl_secs
    }

    pub fn issue(
        &self,
        contact_id: Uuid,
        run_id: Uuid,
        allow_tools: bool,
        tools: Vec<String>,
        net_allow: Vec<String>,
        now: DateTime<Utc>,
    ) -> AppResult<(String, DateTime<Utc>)> {
        let exp = now + Duration::seconds(self.ttl_secs);
        let claims = SandboxClaims {
            sub: contact_id,
            run_id,
            aud: SANDBOX_AUDIENCE.to_string(),
            typ: SANDBOX_TOKEN_TYPE.to_string(),
            allow_tools,
            tools,
            net_allow,
            iat: now.timestamp() as usize,
            exp: exp.timestamp() as usize,
        };
        let token = encode(&Header::new(Algorithm::HS256), &claims, &self.encoding)
            .map_err(|e| AppError::internal(anyhow::anyhow!("encode sandbox token: {e}")))?;
        Ok((token, exp))
    }

    pub fn verify(&self, token: &str) -> AppResult<SandboxClaims> {
        let mut validation = Validation::new(Algorithm::HS256);
        validation.leeway = 0;
        validation.validate_aud = true;
        validation.set_audience(&[SANDBOX_AUDIENCE]);
        let data = decode::<SandboxClaims>(token, &self.decoding, &validation).map_err(|err| {
            use jsonwebtoken::errors::ErrorKind;
            match err.kind() {
                ErrorKind::ExpiredSignature => {
                    AppError::unauthorized_code("token_expired", "sandbox token has expired")
                }
                ErrorKind::InvalidAudience => {
                    AppError::unauthorized_code("invalid_token", "sandbox token audience mismatch")
                }
                _ => AppError::unauthorized_code("invalid_token", "sandbox token is invalid"),
            }
        })?;
        if data.claims.typ != SANDBOX_TOKEN_TYPE {
            return Err(AppError::unauthorized_code(
                "invalid_token",
                "sandbox token type mismatch",
            ));
        }
        Ok(data.claims)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "sandbox-test-secret-0123456789abcdef";

    #[test]
    fn issues_and_verifies_sandbox_token_with_expected_claims() {
        let svc = SandboxJwtService::new(SECRET, 900);
        let now = Utc::now();
        let contact = Uuid::new_v4();
        let run = Uuid::new_v4();
        let (token, exp) = svc
            .issue(
                contact,
                run,
                false,
                vec!["memory_search".into(), "reply".into()],
                vec!["example.com".into()],
                now,
            )
            .unwrap();
        assert_eq!(exp, now + Duration::seconds(900));
        let claims = svc.verify(&token).unwrap();
        assert_eq!(claims.sub, contact);
        assert_eq!(claims.run_id, run);
        assert_eq!(claims.aud, "sandbox-gateway");
        assert_eq!(claims.typ, "sandbox");
        assert!(!claims.allow_tools);
        assert_eq!(claims.tools, vec!["memory_search", "reply"]);
        assert_eq!(claims.net_allow, vec!["example.com"]);
        assert_eq!(claims.exp - claims.iat, 900);
        assert!(claims.exp - claims.iat <= MAX_SANDBOX_TOKEN_TTL_SECS as usize);
    }

    #[test]
    fn ttl_is_clamped_to_fifteen_minutes() {
        let svc = SandboxJwtService::new(SECRET, 86_400);
        assert_eq!(svc.ttl_secs(), 900);
        let (token, _) = svc
            .issue(
                Uuid::new_v4(),
                Uuid::new_v4(),
                true,
                vec![],
                vec![],
                Utc::now(),
            )
            .unwrap();
        let claims = svc.verify(&token).unwrap();
        assert_eq!(claims.exp - claims.iat, 900);
    }

    #[test]
    fn rejects_expired_wrong_audience_and_tampered_tokens() {
        let svc = SandboxJwtService::new(SECRET, 900);
        let past = Utc::now() - Duration::seconds(1_000);
        let (expired, _) = svc
            .issue(Uuid::new_v4(), Uuid::new_v4(), true, vec![], vec![], past)
            .unwrap();
        assert_eq!(svc.verify(&expired).unwrap_err().code(), "token_expired");

        let other_aud = SandboxClaims {
            sub: Uuid::new_v4(),
            run_id: Uuid::new_v4(),
            aud: "something-else".into(),
            typ: "sandbox".into(),
            allow_tools: true,
            tools: vec![],
            net_allow: vec![],
            iat: Utc::now().timestamp() as usize,
            exp: (Utc::now() + Duration::seconds(60)).timestamp() as usize,
        };
        let token = encode(&Header::new(Algorithm::HS256), &other_aud, &svc.encoding).unwrap();
        assert_eq!(svc.verify(&token).unwrap_err().code(), "invalid_token");

        let (valid, _) = svc
            .issue(
                Uuid::new_v4(),
                Uuid::new_v4(),
                false,
                vec![],
                vec![],
                Utc::now(),
            )
            .unwrap();
        let other_secret = SandboxJwtService::new("another-secret-0123456789abcdefghij", 900);
        assert_eq!(
            other_secret.verify(&valid).unwrap_err().code(),
            "invalid_token"
        );
        assert_eq!(svc.verify("not.a.jwt").unwrap_err().code(), "invalid_token");
    }
}
