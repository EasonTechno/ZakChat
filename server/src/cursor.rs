//! Opaque list cursors. Clients must treat them as opaque strings.
//!
//! - offset cursors (`o1:<n>`) for offset-paginated lists
//! - moment keyset cursors (`m1:<unix_micros>:<uuid>`) for moments feed

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use chrono::{DateTime, TimeZone, Utc};
use uuid::Uuid;

use crate::error::{AppError, AppResult};

fn invalid() -> AppError {
    AppError::validation("cursor", "cursor 无效或格式错误")
}

fn encode(raw: String) -> String {
    URL_SAFE_NO_PAD.encode(raw)
}

fn decode(raw: &str) -> AppResult<String> {
    let bytes = URL_SAFE_NO_PAD.decode(raw.trim()).map_err(|_| invalid())?;
    String::from_utf8(bytes).map_err(|_| invalid())
}

pub fn encode_offset(offset: i64) -> String {
    encode(format!("o1:{offset}"))
}

pub fn decode_offset(cursor: Option<&str>) -> AppResult<i64> {
    match cursor.map(str::trim).filter(|c| !c.is_empty()) {
        None => Ok(0),
        Some(raw) => {
            let text = decode(raw)?;
            let rest = text.strip_prefix("o1:").ok_or_else(invalid)?;
            let offset = rest.parse::<i64>().map_err(|_| invalid())?;
            if offset < 0 {
                return Err(invalid());
            }
            Ok(offset)
        }
    }
}

pub fn encode_moment_cursor(created_at: DateTime<Utc>, id: Uuid) -> String {
    encode(format!("m1:{}:{}", created_at.timestamp_micros(), id))
}

pub fn decode_moment_cursor(cursor: &str) -> AppResult<(DateTime<Utc>, Uuid)> {
    let text = decode(cursor)?;
    let rest = text.strip_prefix("m1:").ok_or_else(invalid)?;
    let (micros, id) = rest.split_once(':').ok_or_else(invalid)?;
    let micros = micros.parse::<i64>().map_err(|_| invalid())?;
    let created_at = Utc.timestamp_micros(micros).single().ok_or_else(invalid)?;
    let id = Uuid::parse_str(id).map_err(|_| invalid())?;
    Ok((created_at, id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offset_cursor_round_trip() {
        assert_eq!(decode_offset(None).unwrap(), 0);
        assert_eq!(decode_offset(Some(encode_offset(40).as_str())).unwrap(), 40);
        assert!(decode_offset(Some("bad!!")).is_err());
        assert!(decode_offset(Some(&URL_SAFE_NO_PAD.encode("o1:-1"))).is_err());
    }

    #[test]
    fn moment_cursor_round_trip() {
        let now = Utc::now();
        let id = Uuid::new_v4();
        let cursor = encode_moment_cursor(now, id);
        let (at, got) = decode_moment_cursor(&cursor).unwrap();
        assert_eq!(at, now);
        assert_eq!(got, id);
        assert!(decode_moment_cursor("not-a-cursor").is_err());
    }
}
