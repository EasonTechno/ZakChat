//! Application configuration loaded from environment variables.
//! See `server/.env.example` and `server/README.md`.

use std::collections::HashMap;

use anyhow::{anyhow, bail, Result};

#[derive(Debug, Clone)]
pub struct S3Config {
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
    pub access_key_id: String,
    pub secret_access_key: String,
    pub force_path_style: bool,
    pub upload_presign_ttl_secs: u64,
    pub signed_url_ttl_secs: u64,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub env: String,
    pub host: String,
    pub port: u16,

    pub database_url: String,
    pub database_auto_migrate: bool,
    pub database_max_connections: u32,

    pub jwt_secret: String,
    pub access_token_ttl_secs: i64,
    pub refresh_token_ttl_secs: i64,

    /// Shared with the MobileIMSDK Java sidecar (`typ = im` JWT).
    pub im_jwt_secret: String,
    pub im_host: String,
    pub im_tcp_port: u16,
    pub im_use_tls: bool,
    /// Optional HTTP bridge of the MobileIMSDK sidecar (`POST /internal/push`).
    pub im_sidecar_url: Option<String>,
    pub internal_token: Option<String>,

    pub s3: S3Config,

    /// Dev/P1 convenience: newly registered users become Elite so they can
    /// create virtual contacts. Production keeps this false.
    pub register_grants_elite: bool,

    pub reply_worker_enabled: bool,
    pub reply_poll_interval_ms: u64,
    pub reply_batch_size: i64,
    pub reply_max_attempts: i32,
    pub reply_lock_timeout_secs: i64,

    pub max_upload_size_bytes: i64,
    pub message_recall_window_secs: i64,
    pub sync_events_retention_days: i64,
    pub sandbox_idle_timeout_secs: i64,
    pub sandbox_image: String,
    pub group_max_virtual_contacts: i64,
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let vars: HashMap<String, String> = std::env::vars().collect();
        Self::from_map(&vars)
    }

    pub fn from_map(vars: &HashMap<String, String>) -> Result<Self> {
        let env = opt(vars, "APP_ENV").unwrap_or_else(|| "development".to_string());
        let host = opt(vars, "APP_HOST").unwrap_or_else(|| "0.0.0.0".to_string());
        let port = parse_or(vars, "APP_PORT", 8080u16)?;

        let database_url = req(vars, "DATABASE_URL")?;
        let database_auto_migrate = parse_bool_or(vars, "DATABASE_AUTO_MIGRATE", true)?;
        let database_max_connections = parse_or(vars, "DATABASE_MAX_CONNECTIONS", 10u32)?;
        if database_max_connections == 0 {
            bail!("DATABASE_MAX_CONNECTIONS must be >= 1");
        }

        let jwt_secret = req(vars, "JWT_SECRET")?;
        if jwt_secret.len() < 32 {
            bail!("JWT_SECRET must be at least 32 characters long");
        }
        let access_token_ttl_secs = parse_or(vars, "ACCESS_TOKEN_TTL_SECS", 900i64)?;
        let refresh_token_ttl_days = parse_or(vars, "REFRESH_TOKEN_TTL_DAYS", 30i64)?;
        if access_token_ttl_secs <= 0 || refresh_token_ttl_days <= 0 {
            bail!("token TTLs must be positive");
        }
        let refresh_token_ttl_secs = refresh_token_ttl_days
            .checked_mul(86_400)
            .ok_or_else(|| anyhow!("REFRESH_TOKEN_TTL_DAYS is too large"))?;

        let im_jwt_secret =
            opt(vars, "IM_JWT_SECRET").unwrap_or_else(|| format!("im-{jwt_secret}"));
        if im_jwt_secret.len() < 32 {
            bail!("IM_JWT_SECRET must be at least 32 characters long");
        }
        let im_host = opt(vars, "IM_HOST").unwrap_or_else(|| "localhost".to_string());
        let im_tcp_port = parse_or(vars, "IM_TCP_PORT", 8901u16)?;
        let im_use_tls = parse_bool_or(vars, "IM_USE_TLS", false)?;
        let im_sidecar_url = opt(vars, "IM_SIDECAR_URL");
        let internal_token = opt(vars, "INTERNAL_TOKEN");

        let s3 = S3Config {
            endpoint: opt(vars, "S3_ENDPOINT").unwrap_or_else(|| "http://localhost:9000".into()),
            region: opt(vars, "S3_REGION").unwrap_or_else(|| "us-east-1".into()),
            bucket: opt(vars, "S3_BUCKET").unwrap_or_else(|| "zakchat-media".into()),
            access_key_id: opt(vars, "S3_ACCESS_KEY_ID")
                .or_else(|| opt(vars, "S3_ACCESS_KEY"))
                .unwrap_or_else(|| "minioadmin".into()),
            secret_access_key: opt(vars, "S3_SECRET_ACCESS_KEY")
                .or_else(|| opt(vars, "S3_SECRET_KEY"))
                .unwrap_or_else(|| "minioadmin".into()),
            force_path_style: parse_bool_or(vars, "S3_FORCE_PATH_STYLE", true)?,
            upload_presign_ttl_secs: parse_or(vars, "S3_UPLOAD_PRESIGN_TTL_SECS", 600u64)?,
            signed_url_ttl_secs: parse_or(vars, "ATTACHMENT_SIGNED_URL_TTL_SECONDS", 3600u64)?
                .min(604_800),
        };
        if s3.upload_presign_ttl_secs == 0 || s3.upload_presign_ttl_secs > 604_800 {
            bail!("S3_UPLOAD_PRESIGN_TTL_SECS must be between 1 and 604800");
        }

        let register_grants_elite = parse_bool_or(vars, "REGISTER_GRANTS_ELITE", false)?;
        let reply_worker_enabled = parse_bool_or(vars, "REPLY_WORKER_ENABLED", true)?;
        let reply_poll_interval_ms = parse_or(vars, "REPLY_POLL_INTERVAL_MS", 500u64)?;
        let reply_batch_size = parse_or(vars, "REPLY_BATCH_SIZE", 10i64)?;
        let reply_max_attempts = parse_or(vars, "REPLY_MAX_ATTEMPTS", 3i32)?;
        let reply_lock_timeout_secs = parse_or(vars, "REPLY_LOCK_TIMEOUT_SECS", 120i64)?;

        let max_upload_size_bytes = parse_or(vars, "MAX_UPLOAD_SIZE_BYTES", 104_857_600i64)?;
        let message_recall_window_secs = parse_or(vars, "MESSAGE_RECALL_WINDOW_SECS", 120i64)?;
        let sync_events_retention_days = parse_or(vars, "SYNC_EVENTS_RETENTION_DAYS", 30i64)?;
        let sandbox_idle_timeout_secs = parse_or(vars, "SANDBOX_IDLE_TIMEOUT", 900i64)?;
        let sandbox_image =
            opt(vars, "SANDBOX_IMAGE").unwrap_or_else(|| "zakchat/sandbox-pi:dev".into());
        let group_max_virtual_contacts = parse_or(vars, "GROUP_MAX_VIRTUAL_CONTACTS", 10i64)?;

        Ok(Self {
            env,
            host,
            port,
            database_url,
            database_auto_migrate,
            database_max_connections,
            jwt_secret,
            access_token_ttl_secs,
            refresh_token_ttl_secs,
            im_jwt_secret,
            im_host,
            im_tcp_port,
            im_use_tls,
            im_sidecar_url,
            internal_token,
            s3,
            register_grants_elite,
            reply_worker_enabled,
            reply_poll_interval_ms,
            reply_batch_size,
            reply_max_attempts,
            reply_lock_timeout_secs,
            max_upload_size_bytes,
            message_recall_window_secs,
            sync_events_retention_days,
            sandbox_idle_timeout_secs,
            sandbox_image,
            group_max_virtual_contacts,
        })
    }

    pub fn bind_addr(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }

    /// Deterministic configuration for in-memory tests (no external services).
    pub fn for_tests() -> Self {
        Self::for_tests_with_elite(true)
    }

    pub fn for_tests_with_elite(register_grants_elite: bool) -> Self {
        let mut vars = HashMap::new();
        vars.insert(
            "DATABASE_URL".to_string(),
            "postgres://unused:unused@localhost/unused".to_string(),
        );
        vars.insert(
            "JWT_SECRET".to_string(),
            "zakchat-test-only-secret-0123456789abcdef".to_string(),
        );
        vars.insert(
            "IM_JWT_SECRET".to_string(),
            "zakchat-test-im-secret-0123456789abcdef".to_string(),
        );
        vars.insert(
            "S3_ENDPOINT".to_string(),
            "http://localhost:9000".to_string(),
        );
        vars.insert("S3_BUCKET".to_string(), "zakchat-media-test".to_string());
        vars.insert(
            "S3_ACCESS_KEY_ID".to_string(),
            "test-access-key".to_string(),
        );
        vars.insert(
            "S3_SECRET_ACCESS_KEY".to_string(),
            "test-secret-key".to_string(),
        );
        vars.insert("REPLY_WORKER_ENABLED".to_string(), "false".to_string());
        vars.insert(
            "REGISTER_GRANTS_ELITE".to_string(),
            if register_grants_elite {
                "true"
            } else {
                "false"
            }
            .to_string(),
        );
        Self::from_map(&vars).expect("test config must be valid")
    }
}

fn opt(vars: &HashMap<String, String>, key: &str) -> Option<String> {
    vars.get(key)
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn req(vars: &HashMap<String, String>, key: &str) -> Result<String> {
    opt(vars, key).ok_or_else(|| anyhow!("missing required environment variable {key}"))
}

fn parse_or<T>(vars: &HashMap<String, String>, key: &str, default: T) -> Result<T>
where
    T: std::str::FromStr,
    T::Err: std::fmt::Display,
{
    match opt(vars, key) {
        None => Ok(default),
        Some(raw) => raw
            .parse::<T>()
            .map_err(|e| anyhow!("invalid value for {key}: {e}")),
    }
}

fn parse_bool_or(vars: &HashMap<String, String>, key: &str, default: bool) -> Result<bool> {
    match opt(vars, key) {
        None => Ok(default),
        Some(raw) => match raw.to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" | "on" => Ok(true),
            "false" | "0" | "no" | "off" => Ok(false),
            _ => Err(anyhow!("invalid boolean for {key}: {raw}")),
        },
    }
}

pub fn ensure_valid_config(config: &Config) -> Result<()> {
    if config.host.trim().is_empty() {
        bail!("APP_HOST must not be empty");
    }
    url::Url::parse(&config.s3.endpoint)
        .map_err(|e| anyhow!("S3_ENDPOINT must be a valid URL: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect()
    }

    #[test]
    fn minimal_config_uses_documented_defaults() {
        let vars = map(&[
            (
                "DATABASE_URL",
                "postgres://zakchat:zakchat@localhost:5432/zakchat",
            ),
            ("JWT_SECRET", "0123456789abcdef0123456789abcdef"),
        ]);
        let cfg = Config::from_map(&vars).unwrap();
        assert_eq!(cfg.port, 8080);
        assert_eq!(cfg.s3.bucket, "zakchat-media");
        assert_eq!(cfg.im_tcp_port, 8901);
        assert_eq!(cfg.s3.upload_presign_ttl_secs, 600);
        assert_eq!(cfg.s3.signed_url_ttl_secs, 3600);
        assert_eq!(cfg.refresh_token_ttl_secs, 30 * 86_400);
        assert_eq!(cfg.message_recall_window_secs, 120);
        assert!(!cfg.register_grants_elite);
    }

    #[test]
    fn missing_database_url_is_rejected() {
        let vars = map(&[("JWT_SECRET", "0123456789abcdef0123456789abcdef")]);
        assert!(Config::from_map(&vars)
            .unwrap_err()
            .to_string()
            .contains("DATABASE_URL"));
    }

    #[test]
    fn short_jwt_secret_is_rejected() {
        let vars = map(&[
            ("DATABASE_URL", "postgres://x"),
            ("JWT_SECRET", "too-short"),
        ]);
        assert!(Config::from_map(&vars)
            .unwrap_err()
            .to_string()
            .contains("JWT_SECRET"));
    }

    #[test]
    fn invalid_port_is_rejected() {
        let vars = map(&[
            ("DATABASE_URL", "postgres://x"),
            ("JWT_SECRET", "0123456789abcdef0123456789abcdef"),
            ("APP_PORT", "not-a-port"),
        ]);
        assert!(Config::from_map(&vars).is_err());
    }

    #[test]
    fn optional_flags_are_parsed() {
        let vars = map(&[
            ("DATABASE_URL", "postgres://x"),
            ("JWT_SECRET", "0123456789abcdef0123456789abcdef"),
            ("IM_JWT_SECRET", "0123456789abcdef0123456789abcdefim"),
            ("REGISTER_GRANTS_ELITE", "true"),
            ("IM_SIDECAR_URL", "http://sidecar:8099"),
            ("APP_PORT", "9090"),
        ]);
        let cfg = Config::from_map(&vars).unwrap();
        assert!(cfg.register_grants_elite);
        assert_eq!(cfg.im_sidecar_url.as_deref(), Some("http://sidecar:8099"));
        assert_eq!(cfg.port, 9090);
    }

    #[test]
    fn test_config_is_valid() {
        let cfg = Config::for_tests();
        ensure_valid_config(&cfg).unwrap();
        assert!(cfg.register_grants_elite);
    }
}
