//! JWT access tokens (`typ=access`) and MobileIMSDK login tokens (`typ=im`).

use chrono::{DateTime, Duration, Utc};
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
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
        Ok(data.claims)
    }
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
        let (token, jti, _) = s.issue_access(user_id, "device-0001", now).unwrap();
        let claims = s.decode_access(&token).unwrap();
        assert_eq!(claims.sub, user_id);
        assert_eq!(claims.did, "device-0001");
        assert_eq!(claims.jti, jti);
        assert_eq!(claims.typ, "access");
    }

    #[test]
    fn rejects_expired_and_garbage_access_tokens() {
        let s = svc();
        let past = Utc::now() - Duration::seconds(3_600);
        let (token, _, _) = s.issue_access(Uuid::new_v4(), "device-0001", past).unwrap();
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
        let (im_token, _) = s
            .issue_im(user_id, "device-0001", "uabc", Utc::now())
            .unwrap();
        let im = s.decode_im(&im_token).unwrap();
        assert_eq!(im.uid, user_id);
        assert_eq!(im.did, "device-0001");
        assert_eq!(im.typ, "im");
        assert_eq!(
            s.decode_access(&im_token).unwrap_err().code(),
            "unauthorized"
        );
        let other = JwtService::new(SECRET, "another-im-secret-0123456789abcdef", 900);
        assert!(other.decode_im(&im_token).is_err());
    }
}
