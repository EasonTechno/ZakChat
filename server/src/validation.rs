//! Pure validation helpers shared by services and routes.

use crate::error::{AppError, AppResult};

pub const USERNAME_MIN: usize = 3;
pub const USERNAME_MAX: usize = 32;
pub const PASSWORD_MIN: usize = 8;
pub const PASSWORD_MAX: usize = 72;
pub const DISPLAY_NAME_MAX: usize = 32;
pub const BIO_MAX: usize = 200;
pub const PERSONA_MIN: usize = 1;
pub const PERSONA_MAX: usize = 8_000;
pub const DISTILLED_PERSONA_MAX: usize = 4_000;
pub const TAGLINE_MAX: usize = 80;
pub const GREETING_MAX: usize = 500;
pub const MESSAGE_TEXT_MIN: usize = 1;
pub const MESSAGE_TEXT_MAX: usize = 4_000;
pub const MESSAGE_CAPTION_MAX: usize = 500;
pub const ATTACHMENTS_MAX: usize = 9;
pub const MENTIONS_MAX: usize = 20;
pub const MOMENT_CONTENT_MAX: usize = 2_000;
pub const MOMENT_MEDIA_MAX: usize = 9;
pub const COMMENT_MAX: usize = 500;
pub const MEMORY_MAX: usize = 1_000;
pub const FRIEND_MESSAGE_MAX: usize = 100;
pub const GROUP_NAME_MAX: usize = 64;
pub const GROUP_ANNOUNCEMENT_MAX: usize = 500;
pub const GROUP_NICKNAME_MAX: usize = 32;
pub const GROUP_WELCOME_MAX: usize = 500;
pub const GROUP_JOIN_MESSAGE_MAX: usize = 100;
pub const GROUP_MAX_MEMBERS: i32 = 1_000;
pub const FILE_NAME_MAX: usize = 255;
pub const DEVICE_ID_MIN: usize = 8;
pub const DEVICE_ID_MAX: usize = 64;
pub const EMAIL_MAX: usize = 254;
pub const AVATAR_URL_MAX: usize = 2048;

/// Owner-approved mainstream email domains (can be overridden/extended via
/// `AUTH_EMAIL_DOMAINS`). Stored lowercase; matching is exact-domain.
pub const DEFAULT_EMAIL_DOMAINS: &[&str] = &[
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

fn char_len(s: &str) -> usize {
    s.chars().count()
}

pub fn validate_username(username: &str) -> AppResult<String> {
    let lower = username.trim().to_ascii_lowercase();
    let len = char_len(&lower);
    if !(USERNAME_MIN..=USERNAME_MAX).contains(&len)
        || !lower
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    {
        return Err(AppError::validation(
            "username",
            format!("username 必须是 {USERNAME_MIN}-{USERNAME_MAX} 位小写字母、数字或下划线"),
        ));
    }
    Ok(lower)
}

/// Validates email syntax and returns the normalized lowercase form.
/// Domain allow-list errors are reported separately (`email_domain_not_allowed`).
pub fn normalize_email(email: &str) -> AppResult<String> {
    let normalized = email.trim().to_ascii_lowercase();
    let invalid = || {
        AppError::validation(
            "email",
            "邮箱格式不正确（示例：name@example.com）".to_string(),
        )
    };
    if normalized.is_empty()
        || normalized.len() > EMAIL_MAX
        || normalized.contains(char::is_whitespace)
    {
        return Err(invalid());
    }
    let mut parts = normalized.split('@');
    let Some(local) = parts.next() else {
        return Err(invalid());
    };
    let Some(domain) = parts.next() else {
        return Err(invalid());
    };
    if parts.next().is_some() || local.is_empty() || domain.is_empty() {
        return Err(invalid());
    }
    if local.len() > 64
        || local.starts_with('.')
        || local.ends_with('.')
        || local.contains("..")
        || !local.chars().all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || ".!#$%&'*+/=?^_`{|}~-".contains(c)
        })
    {
        return Err(invalid());
    }
    if domain.len() < 3 || domain.len() > 253 || !domain.contains('.') {
        return Err(invalid());
    }
    if !domain.split('.').all(|label| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    }) {
        return Err(invalid());
    }
    Ok(normalized)
}

/// Domain part of an already-normalized email.
pub fn email_domain(email: &str) -> &str {
    email.rsplit_once('@').map(|(_, d)| d).unwrap_or_default()
}

pub fn validate_avatar_url(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if trimmed.chars().count() > AVATAR_URL_MAX {
        return Err(AppError::validation(
            "avatar_url",
            format!("avatar_url 不能超过 {AVATAR_URL_MAX} 字符"),
        ));
    }
    let parsed = url::Url::parse(trimmed)
        .map_err(|_| AppError::validation("avatar_url", "avatar_url 必须是合法 URL"))?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err(AppError::validation(
            "avatar_url",
            "avatar_url 仅支持 http/https URL",
        ));
    }
    Ok(trimmed.to_string())
}

pub fn validate_password(password: &str) -> AppResult<()> {
    let len = char_len(password);
    if !(PASSWORD_MIN..=PASSWORD_MAX).contains(&len) {
        return Err(AppError::validation(
            "password",
            format!("password 长度必须在 {PASSWORD_MIN}-{PASSWORD_MAX} 之间"),
        ));
    }
    Ok(())
}

pub fn validate_display_name(name: &str) -> AppResult<String> {
    let trimmed = name.trim();
    let len = char_len(trimmed);
    if len == 0 || len > DISPLAY_NAME_MAX {
        return Err(AppError::validation(
            "display_name",
            format!("display_name 长度必须在 1-{DISPLAY_NAME_MAX} 之间"),
        ));
    }
    Ok(trimmed.to_string())
}

pub fn validate_bio(bio: &str) -> AppResult<String> {
    let trimmed = bio.trim();
    if char_len(trimmed) > BIO_MAX {
        return Err(AppError::validation(
            "bio",
            format!("bio 不能超过 {BIO_MAX} 字符"),
        ));
    }
    Ok(trimmed.to_string())
}

pub fn validate_persona(persona: &str, field: &'static str) -> AppResult<String> {
    let trimmed = persona.trim();
    let len = char_len(trimmed);
    if !(PERSONA_MIN..=PERSONA_MAX).contains(&len) {
        return Err(AppError::validation(
            field,
            format!("{field} 长度必须在 {PERSONA_MIN}-{PERSONA_MAX} 之间"),
        ));
    }
    Ok(trimmed.to_string())
}

pub fn validate_optional_bounded(
    field: &'static str,
    value: Option<&str>,
    max: usize,
) -> AppResult<String> {
    match value {
        None => Ok(String::new()),
        Some(raw) => {
            let trimmed = raw.trim();
            if char_len(trimmed) > max {
                return Err(AppError::validation(
                    field,
                    format!("{field} 不能超过 {max} 字符"),
                ));
            }
            Ok(trimmed.to_string())
        }
    }
}

pub fn validate_text(field: &'static str, value: &str, max: usize) -> AppResult<String> {
    let trimmed = value.trim();
    let len = char_len(trimmed);
    if len == 0 {
        return Err(AppError::validation(field, format!("{field} 不能为空")));
    }
    if len > max {
        return Err(AppError::validation(
            field,
            format!("{field} 不能超过 {max} 字符"),
        ));
    }
    if trimmed.chars().all(|c| c.is_control()) {
        return Err(AppError::validation(
            field,
            format!("{field} 不能仅包含控制字符"),
        ));
    }
    Ok(value.to_string())
}

pub fn validate_optional_text(
    field: &'static str,
    value: Option<&str>,
    max: usize,
) -> AppResult<Option<String>> {
    match value {
        None => Ok(None),
        Some(raw) if raw.trim().is_empty() => Ok(None),
        Some(raw) => {
            if char_len(raw.trim()) > max {
                return Err(AppError::validation(
                    field,
                    format!("{field} 不能超过 {max} 字符"),
                ));
            }
            Ok(Some(raw.to_string()))
        }
    }
}

pub fn normalize_limit(limit: Option<i64>, default: i64, max: i64) -> AppResult<i64> {
    match limit {
        None => Ok(default),
        Some(v) if (1..=max).contains(&v) => Ok(v),
        Some(_) => Err(AppError::validation(
            "limit",
            format!("limit 必须在 1-{max} 之间"),
        )),
    }
}

pub fn validate_message_text(content: &str) -> AppResult<String> {
    let trimmed = content.trim();
    let len = char_len(trimmed);
    if !(MESSAGE_TEXT_MIN..=MESSAGE_TEXT_MAX).contains(&len) {
        return Err(AppError::validation(
            "content",
            format!("文本消息长度必须在 {MESSAGE_TEXT_MIN}-{MESSAGE_TEXT_MAX} 之间"),
        ));
    }
    if trimmed.chars().all(|c| c.is_control()) {
        return Err(AppError::validation(
            "content",
            "文本消息不能仅包含控制字符",
        ));
    }
    Ok(content.to_string())
}

pub fn validate_group_name(name: &str) -> AppResult<String> {
    let trimmed = name.trim();
    let len = char_len(trimmed);
    if len == 0 || len > GROUP_NAME_MAX {
        return Err(AppError::validation(
            "name",
            format!("群名称长度必须在 1-{GROUP_NAME_MAX} 之间"),
        ));
    }
    Ok(trimmed.to_string())
}

pub fn validate_filename(filename: &str) -> AppResult<String> {
    let trimmed = filename.trim();
    if trimmed.is_empty() || char_len(trimmed) > FILE_NAME_MAX {
        return Err(AppError::validation(
            "filename",
            format!("filename 长度必须在 1-{FILE_NAME_MAX} 之间"),
        ));
    }
    Ok(trimmed.to_string())
}

pub fn validate_mime_type(mime: &str) -> AppResult<String> {
    let lower = mime.trim().to_ascii_lowercase();
    let valid = !lower.is_empty()
        && lower.len() <= 127
        && lower.contains('/')
        && lower
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '+' | '.' | '-' | '_'));
    if !valid {
        return Err(AppError::validation(
            "mime_type",
            "mime_type 必须是合法的 MIME 类型",
        ));
    }
    Ok(lower)
}

/// `Content-Type` header normalization: drop parameters and lowercase.
pub fn normalize_mime_header(raw: &str) -> String {
    raw.split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

/// Active/content-executable MIME families rejected for every upload purpose.
const BLOCKED_MIME_MARKERS: &[&str] = &[
    "html",
    "javascript",
    "ecmascript",
    "svg",
    "x-shockwave",
    "x-silverlight",
    "x-httpd",
    "x-msdownload",
    "x-msdos",
    "x-dosexec",
    "x-executable",
    "x-elf",
    "x-mach-binary",
    "x-shellscript",
    "x-sh",
    "x-bat",
    "java-archive",
];

/// Raster image types accepted for `chat_image`, `moment_image` and `avatar`.
/// SVG and other active/vector formats are intentionally excluded.
const ALLOWED_IMAGE_MIMES: &[&str] = &[
    "image/jpeg",
    "image/jpg",
    "image/png",
    "image/gif",
    "image/webp",
    "image/bmp",
    "image/x-ms-bmp",
    "image/heic",
    "image/heif",
    "image/avif",
    "image/tiff",
    "image/x-icon",
    "image/vnd.microsoft.icon",
];

pub fn is_blocked_mime(mime: &str) -> bool {
    let normalized = normalize_mime_header(mime);
    if normalized.is_empty() {
        return true;
    }
    if normalized == "application/xml" || normalized == "text/xml" || normalized.ends_with("+xml") {
        return true;
    }
    BLOCKED_MIME_MARKERS
        .iter()
        .any(|marker| normalized.contains(marker))
}

/// Validates the declared/observed MIME against the purpose policy: global
/// active-content blacklist plus a raster-image allowlist for image purposes.
pub fn validate_media_mime(
    purpose: crate::models::attachment::AttachmentPurpose,
    mime: &str,
) -> AppResult<String> {
    let normalized = validate_mime_type(mime)?;
    if is_blocked_mime(&normalized) {
        return Err(AppError::validation("mime_type", "该文件类型不允许上传"));
    }
    if purpose.requires_image_mime() && !ALLOWED_IMAGE_MIMES.contains(&normalized.as_str()) {
        if normalized.starts_with("image/") {
            return Err(AppError::validation("mime_type", "不支持的图片类型"));
        }
        return Err(AppError::validation("mime_type", "该用途要求 image/* 类型"));
    }
    Ok(normalized)
}

pub fn validate_sha256(sha256: &str) -> AppResult<String> {
    let lower = sha256.trim().to_ascii_lowercase();
    if lower.len() != 64 || !lower.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(AppError::validation(
            "sha256",
            "sha256 必须是 64 位十六进制字符串",
        ));
    }
    Ok(lower)
}

pub fn validate_device_id(device_id: &str) -> AppResult<()> {
    let len = char_len(device_id);
    if !(DEVICE_ID_MIN..=DEVICE_ID_MAX).contains(&len) {
        return Err(AppError::validation(
            "device.device_id",
            format!("device_id 长度必须在 {DEVICE_ID_MIN}-{DEVICE_ID_MAX} 之间"),
        ));
    }
    Ok(())
}

/// Relative path safe object key segment; never contains `/`, `..` as the
/// whole segment, or control characters.
pub fn sanitize_file_name(file_name: &str) -> String {
    let mut out = String::new();
    for c in file_name.trim().chars().take(100) {
        if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
            out.push(c);
        } else {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('.');
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        "file".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn canonical_pair(a: uuid::Uuid, b: uuid::Uuid) -> (uuid::Uuid, uuid::Uuid) {
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}

pub fn direct_key(a: uuid::Uuid, b: uuid::Uuid) -> String {
    let (low, high) = canonical_pair(a, b);
    format!("{low}:{high}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn username_rules() {
        assert_eq!(validate_username("Alice_01").unwrap(), "alice_01");
        assert!(validate_username("ab").is_err());
        assert!(validate_username("bad-name").is_err());
        assert!(validate_username(&"a".repeat(33)).is_err());
    }

    #[test]
    fn password_rules() {
        assert!(validate_password("12345678").is_ok());
        assert!(validate_password("1234567").is_err());
        assert!(validate_password(&"x".repeat(73)).is_err());
    }

    #[test]
    fn message_text_rules() {
        assert!(validate_message_text("hello").is_ok());
        assert!(validate_message_text("   ").is_err());
        assert!(validate_message_text(&"x".repeat(4001)).is_err());
    }

    #[test]
    fn sanitize_file_name_is_safe_segment() {
        let s = sanitize_file_name("../../etc/passwd");
        assert!(!s.contains('/') && s != ".." && s != ".");
        assert_eq!(sanitize_file_name("..."), "file");
        assert_eq!(sanitize_file_name("photo_1.JPG"), "photo_1.JPG");
    }

    #[test]
    fn direct_key_order_independent() {
        let a = uuid::Uuid::parse_str("00000000-0000-0000-0000-000000000001").unwrap();
        let b = uuid::Uuid::parse_str("00000000-0000-0000-0000-000000000002").unwrap();
        assert_eq!(direct_key(a, b), direct_key(b, a));
        assert_eq!(canonical_pair(b, a), (a, b));
    }
}
