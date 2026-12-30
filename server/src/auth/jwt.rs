//! JWT access tokens (`typ=access`) and MobileIMSDK login tokens (`typ=im`).

use chrono::{DateTime, Duration, Utc};
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccessClaims {
    pub sub: Uuid,
    /// device_id
    pub did: String,
    pub typ: String,
    pub exp: usize,
    pub iat: usize,
    pub jti: Uuid,
    /// `users.token_version` at issue time; mismatch ⇒ 401 `token_revoked`.
    /// Defaults to 0 so tokens minted before the claim existed stay valid for
    /// accounts that never bumped their version.
    #[serde(default)]
    pub ver: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImClaims {
    /// im_user_id (`u<uid32>d<dev12>`)
    pub sub: String,
    pub uid: Uuid,
    pub did: String,
    pub typ: String,
    pub exp: usize,
    pub iat: usize,
}

#[derive(Clone)]
pub struct JwtService {
    access_encoding: EncodingKey,
    access_decoding: DecodingKey,
    im_encoding: EncodingKey,
    im_decoding: DecodingKey,
    access_ttl_secs: i64,
    im_ttl_secs: i64,
}

impl std::fmt::Debug for JwtService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JwtService")
            .field("access_ttl_secs", &self.access_ttl_secs)
            .field("im_ttl_secs", &self.im_ttl_secs)
            .finish()
    }
}

impl JwtService {
    pub fn new(secret: &str, im_secret: &str, access_ttl_secs: i64) -> Self {
        Self {
            access_encoding: EncodingKey::from_secret(secret.as_bytes()),
            access_decoding: DecodingKey::from_secret(secret.as_bytes()),
            im_encoding: EncodingKey::from_secret(im_secret.as_bytes()),
            im_decoding: DecodingKey::from_secret(im_secret.as_bytes()),
            access_ttl_secs,
            im_ttl_secs: 24 * 3600,
        }
    }

    pub fn access_ttl_secs(&self) -> i64 {
        self.access_ttl_secs
    }

    pub fn issue_access(
        &self,
        user_id: Uuid,
        device_id: &str,
        token_version: i64,
        now: DateTime<Utc>,
    ) -> AppResult<(String, Uuid, DateTime<Utc>)> {
        let exp = now + Duration::seconds(self.access_ttl_secs);
        let claims = AccessClaims {
            sub: user_id,
            did: device_id.to_string(),
            typ: "access".to_string(),
            exp: exp.timestamp() as usize,
            iat: now.timestamp() as usize,
            jti: Uuid::new_v4(),
            ver: token_version,
        };
        let token = encode(
            &Header::new(Algorithm::HS256),
            &claims,
            &self.access_encoding,
        )
        .map_err(|e| AppError::internal(anyhow::anyhow!("encode access token: {e}")))?;
        Ok((token, claims.jti, exp))
    }

    pub fn decode_access(&self, token: &str) -> AppResult<AccessClaims> {
        let mut validation = Validation::new(Algorithm::HS256);
        validation.leeway = 0;
        validation.validate_aud = false;
        let data = decode::<AccessClaims>(token, &self.access_decoding, &validation)
            .map_err(map_jwt_error)?;
        if data.claims.typ != "access" {
            return Err(AppError::unauthorized());
        }
        Ok(data.claims)
    }

    pub fn issue_im(
        &self,
        user_id: Uuid,
        device_id: &str,
        im_user_id: &str,
        now: DateTime<Utc>,
    ) -> AppResult<(String, DateTime<Utc>)> {
        let exp = now + Duration::seconds(self.im_ttl_secs);
        let claims = ImClaims {
            sub: im_user_id.to_string(),
            uid: user_id,
            did: device_id.to_string(),
            typ: "im".to_string(),
            exp: exp.timestamp() as usize,
            iat: now.timestamp() as usize,
        };
        let token = encode(&Header::new(Algorithm::HS256), &claims, &self.im_encoding)
            .map_err(|e| AppError::internal(anyhow::anyhow!("encode im token: {e}")))?;
        Ok((token, exp))
    }

    pub fn decode_im(&self, token: &str) -> AppResult<ImClaims> {
        let mut validation = Validation::new(Algorithm::HS256);
        validation.leeway = 0;
        validation.validate_aud = false;
        let data =
            decode::<ImClaims>(token, &self.im_decoding, &validation).map_err(map_jwt_error)?;
        if data.claims.typ != "im" {
            return Err(AppError::unauthorized());
        }
        if data.claims.sub != expected_im_user_id(data.claims.uid, &data.claims.did) {
            return Err(AppError::unauthorized_code(
                "invalid_token",
                "im token subject does not match uid/did",
            ));
        }
        Ok(data.claims)
    }
}

/// `u<32-hex user id>d<first 12 hex of sha256(device_id)>` (ADR-005). The
/// Java sidecar computes the same value inside `onUserLoginVerify`.
pub fn expected_im_user_id(uid: Uuid, did: &str) -> String {
    let digest = hex::encode(Sha256::digest(did.as_bytes()));
    format!("u{}d{}", uid.simple(), &digest[..12])
}

fn map_jwt_error(err: jsonwebtoken::errors::Error) -> AppError {
    use jsonwebtoken::errors::ErrorKind;
    match err.kind() {
        ErrorKind::ExpiredSignature => {
            AppError::unauthorized_code("token_expired", "access token 已过期")
        }
        _ => AppError::unauthorized(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "0123456789abcdef0123456789abcdef";
    const IM_SECRET: &str = "im-secret-0123456789abcdef0123456789";

    fn svc() -> JwtService {
        JwtService::new(SECRET, IM_SECRET, 900)
    }

    #[test]
    fn access_token_round_trip() {
        let s = svc();
        let user_id = Uuid::new_v4();
        let now = Utc::now();
        let (token, jti, _) = s.issue_access(user_id, "device-0001", 3, now).unwrap();
        let claims = s.decode_access(&token).unwrap();
        assert_eq!(claims.sub, user_id);
        assert_eq!(claims.did, "device-0001");
        assert_eq!(claims.jti, jti);
        assert_eq!(claims.typ, "access");
        assert_eq!(claims.ver, 3);
    }

    #[test]
    fn rejects_expired_and_garbage_access_tokens() {
        let s = svc();
        let past = Utc::now() - Duration::seconds(3_600);
        let (token, _, _) = s
            .issue_access(Uuid::new_v4(), "device-0001", 0, past)
            .unwrap();
        assert_eq!(s.decode_access(&token).unwrap_err().code(), "token_expired");
        assert_eq!(
            s.decode_access("not.a.jwt").unwrap_err().code(),
            "unauthorized"
        );
    }

    #[test]
    fn im_token_is_signed_with_im_secret_and_rejected_as_access() {
        let s = svc();
        let user_id = Uuid::new_v4();
        let im_user_id = expected_im_user_id(user_id, "device-0001");
        // "u" + 32 hex + "d" + 12 hex = 46 chars (docs/architecture.md ADR-005 says 47).
        assert_eq!(im_user_id.len(), 46);
        assert!(im_user_id.starts_with(&format!("u{}d", user_id.simple())));
        let (im_token, _) = s
            .issue_im(user_id, "device-0001", &im_user_id, Utc::now())
            .unwrap();
        let im = s.decode_im(&im_token).unwrap();
        assert_eq!(im.uid, user_id);
        assert_eq!(im.did, "device-0001");
        assert_eq!(im.sub, im_user_id);
        assert_eq!(im.typ, "im");
        assert_eq!(
            s.decode_access(&im_token).unwrap_err().code(),
            "unauthorized"
        );
        let other = JwtService::new(SECRET, "another-im-secret-0123456789abcdef", 900);
        assert!(other.decode_im(&im_token).is_err());

        // im_user_id must match uid/did (device binding enforced on login).
        let (mismatched, _) = s
            .issue_im(
                user_id,
                "device-0001",
                "u_not_bound_d000000000000",
                Utc::now(),
            )
            .unwrap();
        assert_eq!(
            s.decode_im(&mismatched).unwrap_err().code(),
            "invalid_token"
        );
        let other_device = expected_im_user_id(user_id, "device-0002");
        assert_ne!(im_user_id, other_device);
    }
}
