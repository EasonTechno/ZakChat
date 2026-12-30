//! Process-local sliding-window rate limiter for media endpoints
//! (upload create / complete / content streaming).

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

use chrono::{DateTime, Utc};

use crate::error::{AppError, AppResult};

const MAX_TRACKED_KEYS: usize = 10_000;

#[derive(Default)]
pub struct MediaRateLimiter {
    windows: Mutex<HashMap<String, VecDeque<DateTime<Utc>>>>,
}

impl MediaRateLimiter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Checks and records one hit for `key` in a fixed `window_secs` window.
    /// `limit_per_min == 0` disables enforcement. Exceeding the limit returns
    /// `429 rate_limited` with a `Retry-After` derived from the oldest hit.
    pub fn check(
        &self,
        key: &str,
        limit_per_min: u32,
        window_secs: i64,
        now: DateTime<Utc>,
    ) -> AppResult<()> {
        if limit_per_min == 0 {
            return Ok(());
        }
        let window_secs = window_secs.max(1);
        let cutoff = now - chrono::Duration::seconds(window_secs);
        let mut guard = self.windows.lock().unwrap_or_else(|e| e.into_inner());
        if guard.len() > MAX_TRACKED_KEYS {
            guard.retain(|_, hits| hits.back().is_some_and(|t| *t > cutoff));
        }
        let hits = guard.entry(key.to_string()).or_default();
        while hits.front().is_some_and(|t| *t <= cutoff) {
            hits.pop_front();
        }
        if hits.len() >= limit_per_min as usize {
            let oldest = hits.front().copied().unwrap_or(now);
            let wait_secs = (oldest + chrono::Duration::seconds(window_secs) - now).num_seconds();
            return Err(AppError::rate_limited(
                wait_secs.max(1) as u64,
                "请求过于频繁，请稍后重试",
            ));
        }
        hits.push_back(now);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn sliding_window_blocks_then_recovers_and_respects_zero_limit() {
        let limiter = MediaRateLimiter::new();
        let t0 = Utc.with_ymd_and_hms(2026, 12, 30, 0, 0, 0).unwrap();
        assert!(limiter.check("k", 2, 60, t0).is_ok());
        assert!(limiter.check("k", 2, 60, t0).is_ok());
        let err = limiter
            .check("k", 2, 60, t0 + chrono::Duration::seconds(10))
            .unwrap_err();
        assert_eq!(err.status(), axum::http::StatusCode::TOO_MANY_REQUESTS);
        match err {
            AppError::TooManyRequests {
                code, retry_after, ..
            } => {
                assert_eq!(code, "rate_limited");
                assert_eq!(retry_after, 50);
            }
            other => panic!("unexpected error: {other:?}"),
        }
        // A different key is unaffected.
        assert!(limiter.check("other", 2, 60, t0).is_ok());
        // After the window slides past the hits, requests succeed again.
        assert!(limiter
            .check("k", 2, 60, t0 + chrono::Duration::seconds(61))
            .is_ok());
        // 0 disables enforcement entirely.
        for _ in 0..100 {
            assert!(limiter.check("disabled", 0, 60, t0).is_ok());
        }
    }
}
