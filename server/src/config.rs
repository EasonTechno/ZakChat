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
    /// Retained for backward compatibility with older env files; attachment
    /// DTOs now expose stable `/api/v1/media/{id}/content?token=...` URLs
    /// instead of expiring presigned GET links.
    pub signed_url_ttl_secs: u64,
    /// Optional internal MinIO/S3 endpoint used by the API to stream object
    /// bytes (e.g. `http://minio:9000`); defaults to `endpoint`.
    pub internal_endpoint: Option<String>,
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

    /// Public origin of this API as seen by clients (e.g. `https://82.156.99.214`).
    /// Used to build stable media content URLs and the APK download URL.
    pub public_base_url: String,
    /// HMAC key for stable media content URLs (defaults to a domain-separated
    /// derivation of `JWT_SECRET` when `MEDIA_SIGNING_SECRET` is unset).
    pub media_signing_secret: String,
    /// Directory holding the single latest APK (`ZakChat-latest.apk`) and
    /// `latest.json` served by `GET /api/v1/app/latest` (and Nginx).
    pub app_releases_dir: String,

    /// Dev/P1 convenience: newly registered users become Elite so they can
    /// create virtual contacts. Production keeps this false.
    pub register_grants_elite: bool,
    /// Lowercase mainstream email domains accepted by register
    /// (`AUTH_EMAIL_DOMAINS`, comma separated; defaults to DEFAULT_EMAIL_DOMAINS).
    pub auth_email_domains: Vec<String>,
    /// Mail delivery (Resend). `MAIL_ENABLED=false` disables verification-code
    /// requirement/sending (tests/legacy dev); real key is never persisted/logged.
    pub mail_enabled: bool,
    pub resend_api_key: Option<String>,
    pub mail_from: String,
    /// Resend API endpoint (`RESEND_API_URL`, override for mock tests).
    pub resend_api_url: String,

    /// AES-256-GCM master secret for encrypting user BYOK API keys
    /// (`AI_CONFIG_SECRET`, >=32 chars). Missing = saving a key is rejected.
    pub ai_config_secret: Option<String>,
    /// Timeout for unified LLM calls (suggestions / BYOK replies / distillation).
    pub ai_request_timeout_ms: u64,
    /// Short-lived in-memory cache for AI suggestions per user (0 = disabled).
    pub ai_suggestions_cache_secs: u64,
    /// Per-user limit for AI card generations per 60 seconds (0 = disabled;
    /// cache hits do not count).
    pub ai_suggestions_rate_limit_per_min: u32,
    /// Virtual contact reply engine: `auto` (byok for stub runner, pi otherwise),
    /// `byok` (host-side BYOK LLM), `pi` (agent CLI sandbox) or `stub`.
    pub reply_engine: String,

    /// Optional Redis for P2 execution queues (`zakchat:vc:trigger`, `zakchat:vc:distill`)
    /// and the per-contact distributed lock. Empty = process-local fallback.
    pub redis_url: Option<String>,
    pub vc_trigger_stream: String,
    pub vc_trigger_group: String,
    pub vc_distill_stream: String,
    pub vc_distill_group: String,

    pub reply_worker_enabled: bool,
    pub reply_poll_interval_ms: u64,
    pub reply_batch_size: i64,
    pub reply_max_attempts: i32,
    pub reply_lock_timeout_secs: i64,
    pub reply_debounce_ms: u64,
    pub reply_debounce_max_messages: i64,
    pub reply_debounce_max_wait_ms: u64,
    pub reply_retry_base_ms: i64,
    pub reply_retry_max_ms: i64,
    pub vc_contact_lock_ttl_secs: i64,

    pub distill_worker_enabled: bool,
    pub distill_poll_interval_ms: u64,
    pub distill_batch_size: i64,
    pub distill_lock_timeout_secs: i64,
    /// Debounce window (ms) for auto re-distillation after new messages (~15s).
    pub distill_debounce_ms: u64,
    /// Max LLM attempts within one distillation task (invalid-output retry).
    pub distill_max_attempts: u32,

    pub max_upload_size_bytes: i64,
    /// Purpose-specific upload size caps (each is additionally bounded by
    /// `max_upload_size_bytes`). Images are compressed client-side, so these
    /// stay well below the general cap.
    pub media_max_image_bytes: i64,
    pub media_max_avatar_bytes: i64,
    pub media_max_file_bytes: i64,
    /// Process-local sliding-window rate limits per minute (0 = disabled).
    pub media_upload_rate_limit_per_min: u32,
    pub media_complete_rate_limit_per_min: u32,
    pub media_content_rate_limit_per_min: u32,
    /// Pending uploads and unlinked message attachments older than this are
    /// invalidated by the cleanup worker (seconds).
    pub media_orphan_ttl_secs: i64,
    pub media_cleanup_interval_secs: u64,
    pub media_cleanup_enabled: bool,
    pub message_recall_window_secs: i64,
    pub sync_events_retention_days: i64,
    pub sandbox_enabled: bool,
    pub sandbox_idle_timeout_secs: i64,
    pub sandbox_idle_sweep_interval_ms: u64,
    pub sandbox_image: String,
    pub sandbox_network: String,
    pub sandbox_gateway_url: String,
    pub sandbox_proxy_url: String,
    pub sandbox_jwt_secret: String,
    pub sandbox_token_ttl_secs: i64,
    pub sandbox_exec_timeout_ms: u64,
    pub sandbox_exec_max_output_bytes: usize,
    pub sandbox_max_active: usize,
    /// Network address of the worker-only internal sandbox HTTP server
    /// (`APP_ROLE=worker`, default `0.0.0.0:8091`).
    pub worker_internal_addr: String,
    /// API-role proxy target for sandbox mutations (`APP_ROLE=api`), e.g.
    /// `http://worker:8091`; empty = call the local orchestrator.
    pub sandbox_worker_url: Option<String>,
    /// `docker` (real sandbox), `local` (run agent CLI on host, dev/tests), `stub` (no AI runtime).
    pub sandbox_runner: String,
    pub pi_cli_command: String,
    pub pi_cli_args: Vec<String>,
    pub pi_cli_format: String,
    pub pi_timeout_ms: u64,
    /// Host/worker-visible workspace root; each virtual contact gets
    /// `{workspace_root}/{contact_id}` (bind-mounted at `/workspace` in Docker).
    /// On Docker this path must be identical inside the worker and on the host.
    pub workspace_root: String,
    pub workspace_quota_bytes: u64,
    pub workspace_max_file_bytes: u64,
    pub workspace_max_read_bytes: usize,
    pub workspace_trash_enabled: bool,

    pub sidecar_retry_attempts: u32,
    pub sidecar_retry_base_ms: u64,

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
            internal_endpoint: opt(vars, "S3_INTERNAL_ENDPOINT"),
        };
        if s3.upload_presign_ttl_secs == 0 || s3.upload_presign_ttl_secs > 604_800 {
            bail!("S3_UPLOAD_PRESIGN_TTL_SECS must be between 1 and 604800");
        }
        if let Some(internal) = &s3.internal_endpoint {
            if !(internal.starts_with("http://") || internal.starts_with("https://")) {
                bail!("S3_INTERNAL_ENDPOINT must be an http(s) URL");
            }
        }

        let public_base_url = opt(vars, "PUBLIC_BASE_URL")
            .unwrap_or_else(|| format!("http://localhost:{port}"))
            .trim_end_matches('/')
            .to_string();
        if !(public_base_url.starts_with("http://") || public_base_url.starts_with("https://")) {
            bail!("PUBLIC_BASE_URL must be an http(s) URL");
        }
        let media_signing_secret =
            opt(vars, "MEDIA_SIGNING_SECRET").unwrap_or_else(|| format!("media-{jwt_secret}"));
        if media_signing_secret.len() < 32 {
            bail!("MEDIA_SIGNING_SECRET must be at least 32 characters long");
        }
        let app_releases_dir =
            opt(vars, "APP_RELEASES_DIR").unwrap_or_else(|| "/opt/zakchat/releases".into());

        let redis_url = opt(vars, "REDIS_URL");
        let vc_trigger_stream =
            opt(vars, "VC_TRIGGER_STREAM").unwrap_or_else(|| "zakchat:vc:trigger".into());
        let vc_trigger_group = opt(vars, "VC_TRIGGER_GROUP").unwrap_or_else(|| "vc-workers".into());
        let vc_distill_stream =
            opt(vars, "VC_DISTILL_STREAM").unwrap_or_else(|| "zakchat:vc:distill".into());
        let vc_distill_group =
            opt(vars, "VC_DISTILL_GROUP").unwrap_or_else(|| "vc-distill-workers".into());

        let register_grants_elite = parse_bool_or(vars, "REGISTER_GRANTS_ELITE", false)?;
        let auth_email_domains: Vec<String> = match opt(vars, "AUTH_EMAIL_DOMAINS") {
            Some(raw) => raw
                .split([',', ' ', '\n'])
                .map(|d| d.trim().trim_start_matches('@').to_ascii_lowercase())
                .filter(|d| !d.is_empty())
                .collect(),
            None => crate::validation::DEFAULT_EMAIL_DOMAINS
                .iter()
                .map(|d| (*d).to_string())
                .collect(),
        };
        if auth_email_domains.is_empty() {
            bail!("AUTH_EMAIL_DOMAINS must contain at least one domain");
        }
        let mail_enabled = parse_bool_or(vars, "MAIL_ENABLED", false)?;
        let resend_api_key = opt(vars, "RESEND_API_KEY");
        let mail_from = opt(vars, "MAIL_FROM")
            .unwrap_or_else(|| "ZakChat <no-reply@send.imnzak.cn>".to_string());
        if mail_from.len() > 256 || mail_from.contains(['\r', '\n']) {
            bail!("MAIL_FROM must be a single-line address up to 256 chars");
        }
        let resend_api_url = opt(vars, "RESEND_API_URL")
            .unwrap_or_else(|| "https://api.resend.com/emails".to_string());
        if !(resend_api_url.starts_with("http://") || resend_api_url.starts_with("https://")) {
            bail!("RESEND_API_URL must be an http(s) URL");
        }
        let ai_config_secret = opt(vars, "AI_CONFIG_SECRET");
        if let Some(secret) = &ai_config_secret {
            if secret.len() < 32 {
                bail!("AI_CONFIG_SECRET must be at least 32 characters long");
            }
        }
        let ai_request_timeout_ms = parse_or(vars, "AI_REQUEST_TIMEOUT_MS", 20_000u64)?;
        if !(1_000..=120_000).contains(&ai_request_timeout_ms) {
            bail!("AI_REQUEST_TIMEOUT_MS must be between 1000 and 120000");
        }
        let ai_suggestions_cache_secs = parse_or(vars, "AI_SUGGESTIONS_CACHE_SECS", 120u64)?;
        let ai_suggestions_rate_limit_per_min =
            parse_or(vars, "AI_SUGGESTIONS_RATE_LIMIT_PER_MIN", 10u32)?;
        if ai_suggestions_rate_limit_per_min > 120 {
            bail!("AI_SUGGESTIONS_RATE_LIMIT_PER_MIN must be between 0 and 120");
        }
        let reply_engine = opt(vars, "REPLY_ENGINE").unwrap_or_else(|| "auto".to_string());
        if !matches!(reply_engine.as_str(), "auto" | "byok" | "pi" | "stub") {
            bail!("REPLY_ENGINE must be auto, byok, pi or stub");
        }
        let reply_worker_enabled = parse_bool_or(vars, "REPLY_WORKER_ENABLED", true)?;
        let reply_poll_interval_ms = parse_or(vars, "REPLY_POLL_INTERVAL_MS", 500u64)?;
        let reply_batch_size = parse_or(vars, "REPLY_BATCH_SIZE", 10i64)?;
        let reply_max_attempts = parse_or(vars, "REPLY_MAX_ATTEMPTS", 3i32)?;
        let reply_lock_timeout_secs = parse_or(vars, "REPLY_LOCK_TIMEOUT_SECS", 120i64)?;
        let reply_debounce_ms = parse_or(vars, "REPLY_DEBOUNCE_MS", 1_500u64)?;
        let reply_debounce_max_messages = parse_or(vars, "REPLY_DEBOUNCE_MAX_MESSAGES", 10i64)?;
        let reply_debounce_max_wait_ms = parse_or(vars, "REPLY_DEBOUNCE_MAX_WAIT_MS", 15_000u64)?;
        let reply_retry_base_ms = parse_or(vars, "REPLY_RETRY_BASE_MS", 2_000i64)?;
        let reply_retry_max_ms = parse_or(vars, "REPLY_RETRY_MAX_MS", 30_000i64)?;
        let vc_contact_lock_ttl_secs = parse_or(vars, "VC_CONTACT_LOCK_TTL_SECS", 120i64)?;

        let distill_worker_enabled = parse_bool_or(vars, "DISTILL_WORKER_ENABLED", true)?;
        let distill_poll_interval_ms = parse_or(vars, "DISTILL_POLL_INTERVAL_MS", 500u64)?;
        let distill_batch_size = parse_or(vars, "DISTILL_BATCH_SIZE", 5i64)?;
        let distill_lock_timeout_secs = parse_or(vars, "DISTILL_LOCK_TIMEOUT_SECS", 120i64)?;
        let distill_debounce_ms = parse_or(vars, "DISTILL_DEBOUNCE_MS", 15_000u64)?;
        let distill_max_attempts = parse_or(vars, "DISTILL_MAX_ATTEMPTS", 2u32)?;
        if !(1..=5).contains(&distill_max_attempts) {
            bail!("DISTILL_MAX_ATTEMPTS must be between 1 and 5");
        }

        let max_upload_size_bytes = parse_or(vars, "MAX_UPLOAD_SIZE_BYTES", 104_857_600i64)?;
        let media_max_image_bytes = parse_or(vars, "MEDIA_MAX_IMAGE_BYTES", 20 * 1024 * 1024i64)?;
        let media_max_avatar_bytes = parse_or(vars, "MEDIA_MAX_AVATAR_BYTES", 10 * 1024 * 1024i64)?;
        let media_max_file_bytes = parse_or(vars, "MEDIA_MAX_FILE_BYTES", 100 * 1024 * 1024i64)?;
        for (name, value) in [
            ("MEDIA_MAX_IMAGE_BYTES", media_max_image_bytes),
            ("MEDIA_MAX_AVATAR_BYTES", media_max_avatar_bytes),
            ("MEDIA_MAX_FILE_BYTES", media_max_file_bytes),
        ] {
            if value <= 0 {
                bail!("{name} must be positive");
            }
        }
        let media_upload_rate_limit_per_min =
            parse_or(vars, "MEDIA_UPLOAD_RATE_LIMIT_PER_MIN", 60u32)?;
        let media_complete_rate_limit_per_min =
            parse_or(vars, "MEDIA_COMPLETE_RATE_LIMIT_PER_MIN", 120u32)?;
        let media_content_rate_limit_per_min =
            parse_or(vars, "MEDIA_CONTENT_RATE_LIMIT_PER_MIN", 600u32)?;
        for (name, value) in [
            (
                "MEDIA_UPLOAD_RATE_LIMIT_PER_MIN",
                media_upload_rate_limit_per_min,
            ),
            (
                "MEDIA_COMPLETE_RATE_LIMIT_PER_MIN",
                media_complete_rate_limit_per_min,
            ),
            (
                "MEDIA_CONTENT_RATE_LIMIT_PER_MIN",
                media_content_rate_limit_per_min,
            ),
        ] {
            if value > 100_000 {
                bail!("{name} must be between 0 and 100000");
            }
        }
        let media_orphan_ttl_secs = parse_or(vars, "MEDIA_ORPHAN_TTL_SECS", 86_400i64)?;
        if media_orphan_ttl_secs < 1 {
            bail!("MEDIA_ORPHAN_TTL_SECS must be >= 1");
        }
        let media_cleanup_interval_secs = parse_or(vars, "MEDIA_CLEANUP_INTERVAL_SECS", 3_600u64)?;
        if media_cleanup_interval_secs < 1 {
            bail!("MEDIA_CLEANUP_INTERVAL_SECS must be >= 1");
        }
        let media_cleanup_enabled = parse_bool_or(vars, "MEDIA_CLEANUP_ENABLED", true)?;
        let message_recall_window_secs = parse_or(vars, "MESSAGE_RECALL_WINDOW_SECS", 120i64)?;
        let sync_events_retention_days = parse_or(vars, "SYNC_EVENTS_RETENTION_DAYS", 30i64)?;
        let sandbox_enabled = parse_bool_or(vars, "SANDBOX_ENABLED", true)?;
        let sandbox_idle_timeout_secs = parse_or(vars, "SANDBOX_IDLE_TIMEOUT", 900i64)?;
        let sandbox_idle_sweep_interval_ms =
            parse_or(vars, "SANDBOX_IDLE_SWEEP_INTERVAL_MS", 60_000u64)?;
        let sandbox_image =
            opt(vars, "SANDBOX_IMAGE").unwrap_or_else(|| "zakchat/sandbox-pi:dev".into());
        let sandbox_network =
            opt(vars, "SANDBOX_NETWORK").unwrap_or_else(|| "zakchat_sandbox".into());
        let sandbox_gateway_url = opt(vars, "SANDBOX_GATEWAY_URL")
            .unwrap_or_else(|| "http://sandbox-gateway:8090".into());
        let sandbox_proxy_url =
            opt(vars, "SANDBOX_PROXY_URL").unwrap_or_else(|| "http://sandbox-gateway:3128".into());
        let sandbox_jwt_secret =
            opt(vars, "SANDBOX_JWT_SECRET").unwrap_or_else(|| format!("sandbox-{jwt_secret}"));
        if sandbox_jwt_secret.len() < 32 {
            bail!("SANDBOX_JWT_SECRET must be at least 32 characters long");
        }
        let sandbox_token_ttl_secs = parse_or(vars, "SANDBOX_TOKEN_TTL", 900i64)?;
        if !(60..=900).contains(&sandbox_token_ttl_secs) {
            bail!("SANDBOX_TOKEN_TTL must be between 60 and 900 seconds (15m max)");
        }
        let sandbox_exec_timeout_ms = parse_or(vars, "SANDBOX_EXEC_TIMEOUT_MS", 30_000u64)?;
        if sandbox_exec_timeout_ms == 0 || sandbox_exec_timeout_ms > 30_000 {
            bail!("SANDBOX_EXEC_TIMEOUT_MS must be between 1 and 30000");
        }
        let sandbox_exec_max_output_bytes =
            parse_or(vars, "SANDBOX_EXEC_MAX_OUTPUT_BYTES", 65_536usize)?;
        let sandbox_max_active = parse_or(vars, "SANDBOX_MAX_ACTIVE", 6usize)?;
        let worker_internal_addr =
            opt(vars, "WORKER_INTERNAL_ADDR").unwrap_or_else(|| "0.0.0.0:8091".into());
        let sandbox_worker_url = opt(vars, "SANDBOX_WORKER_URL");
        let sandbox_runner = opt(vars, "SANDBOX_RUNNER").unwrap_or_else(|| "docker".into());
        if !matches!(sandbox_runner.as_str(), "docker" | "local" | "stub") {
            bail!("SANDBOX_RUNNER must be docker, local or stub");
        }
        let pi_cli_format = opt(vars, "PI_CLI_FORMAT").unwrap_or_else(|| "pi_ndjson".into());
        if !matches!(pi_cli_format.as_str(), "pi_ndjson" | "claude_stream_json") {
            bail!("PI_CLI_FORMAT must be pi_ndjson or claude_stream_json");
        }
        let pi_cli_command = opt(vars, "PI_CLI_COMMAND").unwrap_or_else(|| {
            if pi_cli_format == "claude_stream_json" {
                "claude".into()
            } else {
                "pi-cli".into()
            }
        });
        let pi_cli_args_raw = opt(vars, "PI_CLI_ARGS").unwrap_or_else(|| {
            if pi_cli_format == "claude_stream_json" {
                "-p --output-format stream-json --verbose".into()
            } else {
                String::new()
            }
        });
        let pi_cli_args: Vec<String> = pi_cli_args_raw
            .split_whitespace()
            .map(|s| s.to_string())
            .collect();
        let pi_timeout_ms = parse_or(vars, "PI_RUN_TIMEOUT_MS", 120_000u64)?;
        if !(1_000..=600_000).contains(&pi_timeout_ms) {
            bail!("PI_RUN_TIMEOUT_MS must be between 1000 and 600000");
        }
        let workspace_root = opt(vars, "WORKSPACE_ROOT")
            .unwrap_or_else(|| "/var/lib/zakchat/workspaces".to_string());
        let workspace_quota_bytes = parse_or(vars, "WORKSPACE_QUOTA_BYTES", 256u64 * 1024 * 1024)?;
        if !(4096..=4u64 * 1024 * 1024 * 1024).contains(&workspace_quota_bytes) {
            bail!("WORKSPACE_QUOTA_BYTES must be between 4096 and 4294967296 (4 GiB)");
        }
        let workspace_max_file_bytes =
            parse_or(vars, "WORKSPACE_MAX_FILE_BYTES", 8u64 * 1024 * 1024)?;
        if workspace_max_file_bytes < 1024 || workspace_max_file_bytes > workspace_quota_bytes {
            bail!("WORKSPACE_MAX_FILE_BYTES must be >= 1024 and <= WORKSPACE_QUOTA_BYTES");
        }
        let workspace_max_read_bytes = parse_or(vars, "WORKSPACE_MAX_READ_BYTES", 262_144usize)?;
        if !(1024..=16 * 1024 * 1024).contains(&workspace_max_read_bytes) {
            bail!("WORKSPACE_MAX_READ_BYTES must be between 1024 and 16777216");
        }
        let workspace_trash_enabled = parse_bool_or(vars, "WORKSPACE_TRASH_ENABLED", true)?;
        let sidecar_retry_attempts = parse_or(vars, "SIDECAR_RETRY_ATTEMPTS", 3u32)?;
        let sidecar_retry_base_ms = parse_or(vars, "SIDECAR_RETRY_BASE_MS", 200u64)?;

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
            public_base_url,
            media_signing_secret,
            app_releases_dir,
            redis_url,
            vc_trigger_stream,
            vc_trigger_group,
            vc_distill_stream,
            vc_distill_group,
            register_grants_elite,
            auth_email_domains,
            mail_enabled,
            resend_api_key,
            mail_from,
            resend_api_url,
            ai_config_secret,
            ai_request_timeout_ms,
            ai_suggestions_cache_secs,
            ai_suggestions_rate_limit_per_min,
            reply_engine,
            reply_worker_enabled,
            reply_poll_interval_ms,
            reply_batch_size,
            reply_max_attempts,
            reply_lock_timeout_secs,
            reply_debounce_ms,
            reply_debounce_max_messages,
            reply_debounce_max_wait_ms,
            reply_retry_base_ms,
            reply_retry_max_ms,
            vc_contact_lock_ttl_secs,
            distill_worker_enabled,
            distill_poll_interval_ms,
            distill_batch_size,
            distill_lock_timeout_secs,
            distill_debounce_ms,
            distill_max_attempts,
            max_upload_size_bytes,
            media_max_image_bytes,
            media_max_avatar_bytes,
            media_max_file_bytes,
            media_upload_rate_limit_per_min,
            media_complete_rate_limit_per_min,
            media_content_rate_limit_per_min,
            media_orphan_ttl_secs,
            media_cleanup_interval_secs,
            media_cleanup_enabled,
            message_recall_window_secs,
            sync_events_retention_days,
            sandbox_enabled,
            sandbox_idle_timeout_secs,
            sandbox_idle_sweep_interval_ms,
            sandbox_image,
            sandbox_network,
            sandbox_gateway_url,
            sandbox_proxy_url,
            sandbox_jwt_secret,
            sandbox_token_ttl_secs,
            sandbox_exec_timeout_ms,
            sandbox_exec_max_output_bytes,
            sandbox_max_active,
            worker_internal_addr,
            sandbox_worker_url,
            sandbox_runner,
            pi_cli_command,
            pi_cli_args,
            pi_cli_format,
            pi_timeout_ms,
            workspace_root,
            workspace_quota_bytes,
            workspace_max_file_bytes,
            workspace_max_read_bytes,
            workspace_trash_enabled,
            sidecar_retry_attempts,
            sidecar_retry_base_ms,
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
        vars.insert("DISTILL_WORKER_ENABLED".to_string(), "false".to_string());
        vars.insert(
            "WORKSPACE_ROOT".to_string(),
            std::env::temp_dir()
                .join(format!("zakchat-test-ws-{}", uuid::Uuid::new_v4()))
                .to_string_lossy()
                .to_string(),
        );
        vars.insert("REPLY_DEBOUNCE_MS".to_string(), "0".to_string());
        vars.insert("REPLY_RETRY_BASE_MS".to_string(), "100".to_string());
        vars.insert("SANDBOX_RUNNER".to_string(), "stub".to_string());
        vars.insert(
            "SANDBOX_JWT_SECRET".to_string(),
            "zakchat-test-sandbox-secret-0123456789".to_string(),
        );
        vars.insert("MAIL_ENABLED".to_string(), "false".to_string());
        vars.insert(
            "PUBLIC_BASE_URL".to_string(),
            "http://localhost:8080".to_string(),
        );
        vars.insert(
            "MEDIA_SIGNING_SECRET".to_string(),
            "zakchat-test-media-signing-secret-0123456789".to_string(),
        );
        vars.insert(
            "APP_RELEASES_DIR".to_string(),
            std::env::temp_dir()
                .join(format!("zakchat-test-releases-{}", uuid::Uuid::new_v4()))
                .to_string_lossy()
                .to_string(),
        );
        vars.insert(
            "AI_CONFIG_SECRET".to_string(),
            "zakchat-test-ai-config-secret-0123456789abcdef".to_string(),
        );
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
        assert_eq!(cfg.public_base_url, "http://localhost:8080");
        assert_eq!(cfg.app_releases_dir, "/opt/zakchat/releases");
        assert!(cfg.media_signing_secret.starts_with("media-"));
        assert!(cfg.s3.internal_endpoint.is_none());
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
