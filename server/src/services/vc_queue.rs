//! P2 virtual-contact execution queues + distributed per-contact lock.
//!
//! Redis Streams (`zakchat:vc:trigger`, `zakchat:vc:distill`) are the durable
//! wake-up/queue transport; PostgreSQL `vc_triggers.available_at` /
//! `persona_distillations.status` remain the fallback poll source so a Redis
//! outage never loses work. Consumers ack stream entries after processing;
//! workers always claim from PostgreSQL atomically (`FOR UPDATE SKIP LOCKED`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use redis::Value as RedisValue;
use serde_json::Value;
use uuid::Uuid;

use crate::config::Config;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VcQueueKind {
    Trigger,
    Distill,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VcQueueMessage {
    pub id: String,
    pub entity_id: Uuid,
    pub payload: Value,
}

#[async_trait]
pub trait VcQueue: Send + Sync {
    async fn enqueue(
        &self,
        kind: VcQueueKind,
        entity_id: Uuid,
        payload: Value,
    ) -> Result<(), String>;
    /// Reads new messages from the consumer group (`>`), blocking up to
    /// `block_ms`. Returns an empty list when nothing is available or Redis
    /// is not configured.
    async fn read(
        &self,
        kind: VcQueueKind,
        consumer: &str,
        count: usize,
        block_ms: usize,
    ) -> Vec<VcQueueMessage>;
    async fn ack(&self, kind: VcQueueKind, id: &str) -> Result<(), String>;
}

/// No-op queue: DB polling still delivers everything (used when `REDIS_URL` is unset
/// and by unit tests that do not inspect queue traffic).
#[derive(Default)]
pub struct NoopVcQueue;

#[async_trait]
impl VcQueue for NoopVcQueue {
    async fn enqueue(
        &self,
        _kind: VcQueueKind,
        _entity_id: Uuid,
        _payload: Value,
    ) -> Result<(), String> {
        Ok(())
    }

    async fn read(
        &self,
        _kind: VcQueueKind,
        _consumer: &str,
        _count: usize,
        _block_ms: usize,
    ) -> Vec<VcQueueMessage> {
        Vec::new()
    }

    async fn ack(&self, _kind: VcQueueKind, _id: &str) -> Result<(), String> {
        Ok(())
    }
}

/// In-memory recording queue for tests (asserts enqueue/ack behaviour).
#[derive(Default)]
pub struct RecordingVcQueue {
    published: Mutex<Vec<(VcQueueKind, Uuid, Value)>>,
    acked: Mutex<Vec<String>>,
}

impl RecordingVcQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn published(&self) -> Vec<(VcQueueKind, Uuid, Value)> {
        self.published
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn acked(&self) -> Vec<String> {
        self.acked.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

#[async_trait]
impl VcQueue for RecordingVcQueue {
    async fn enqueue(
        &self,
        kind: VcQueueKind,
        entity_id: Uuid,
        payload: Value,
    ) -> Result<(), String> {
        self.published
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((kind, entity_id, payload));
        Ok(())
    }

    async fn read(
        &self,
        _kind: VcQueueKind,
        _consumer: &str,
        _count: usize,
        _block_ms: usize,
    ) -> Vec<VcQueueMessage> {
        Vec::new()
    }

    async fn ack(&self, _kind: VcQueueKind, id: &str) -> Result<(), String> {
        self.acked
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(id.to_string());
        Ok(())
    }
}

fn redis_value_text(value: &RedisValue) -> Option<String> {
    match value {
        RedisValue::BulkString(bytes) => Some(String::from_utf8_lossy(bytes).to_string()),
        RedisValue::SimpleString(text) => Some(text.clone()),
        RedisValue::VerbatimString { format: _, text } => Some(text.clone()),
        RedisValue::Int(number) => Some(number.to_string()),
        _ => None,
    }
}

/// Parses the XREADGROUP reply:
/// `[[stream, [[entry_id, [field, value, ...]], ...]], ...]`.
pub(crate) fn parse_xreadgroup_reply(value: &RedisValue) -> Vec<VcQueueMessage> {
    let mut out = Vec::new();
    let RedisValue::Array(streams) = value else {
        return out;
    };
    for stream in streams {
        let RedisValue::Array(parts) = stream else {
            continue;
        };
        let Some(RedisValue::Array(entries)) = parts.get(1) else {
            continue;
        };
        for entry in entries {
            let RedisValue::Array(entry_parts) = entry else {
                continue;
            };
            let Some(id) = entry_parts.first().and_then(redis_value_text) else {
                continue;
            };
            let Some(RedisValue::Array(fields)) = entry_parts.get(1) else {
                continue;
            };
            let mut entity_id: Option<Uuid> = None;
            let mut payload = Value::Null;
            let mut i = 0;
            while i + 1 < fields.len() {
                let key = redis_value_text(&fields[i]).unwrap_or_default();
                let val = redis_value_text(&fields[i + 1]).unwrap_or_default();
                match key.as_str() {
                    "entity_id" | "trigger_id" | "distillation_id" => {
                        entity_id = Uuid::parse_str(&val).ok();
                        if let Ok(parsed) = serde_json::from_str::<Value>(&val) {
                            payload = parsed;
                        }
                    }
                    "payload" => {
                        if let Ok(parsed) = serde_json::from_str::<Value>(&val) {
                            if let Some(id) = parsed
                                .get("trigger_id")
                                .or_else(|| parsed.get("distillation_id"))
                                .or_else(|| parsed.get("entity_id"))
                                .and_then(|v| v.as_str())
                                .and_then(|s| Uuid::parse_str(s).ok())
                            {
                                entity_id = Some(id);
                            }
                            payload = parsed;
                        }
                    }
                    _ => {}
                }
                i += 2;
            }
            if let Some(entity_id) = entity_id {
                out.push(VcQueueMessage {
                    id,
                    entity_id,
                    payload,
                });
            }
        }
    }
    out
}

pub struct RedisVcQueue {
    client: redis::Client,
    trigger_stream: String,
    distill_stream: String,
    trigger_group: String,
    distill_group: String,
    groups_ready: tokio::sync::Mutex<bool>,
}

impl RedisVcQueue {
    pub fn from_config(config: &Config) -> Result<Self, String> {
        let url = config
            .redis_url
            .as_deref()
            .ok_or_else(|| "REDIS_URL not set".to_string())?;
        Self::new(
            url,
            &config.vc_trigger_stream,
            &config.vc_trigger_group,
            &config.vc_distill_stream,
            &config.vc_distill_group,
        )
    }

    pub fn new(
        redis_url: &str,
        trigger_stream: &str,
        trigger_group: &str,
        distill_stream: &str,
        distill_group: &str,
    ) -> Result<Self, String> {
        let client =
            redis::Client::open(redis_url).map_err(|e| format!("invalid REDIS_URL: {e}"))?;
        Ok(Self {
            client,
            trigger_stream: trigger_stream.to_string(),
            distill_stream: distill_stream.to_string(),
            trigger_group: trigger_group.to_string(),
            distill_group: distill_group.to_string(),
            groups_ready: tokio::sync::Mutex::new(false),
        })
    }

    fn stream_and_group(&self, kind: VcQueueKind) -> (&str, &str) {
        match kind {
            VcQueueKind::Trigger => (&self.trigger_stream, &self.trigger_group),
            VcQueueKind::Distill => (&self.distill_stream, &self.distill_group),
        }
    }

    async fn conn(&self) -> Result<redis::aio::MultiplexedConnection, String> {
        self.client
            .get_multiplexed_async_connection()
            .await
            .map_err(|e| format!("redis connect failed: {e}"))
    }

    async fn ensure_groups(&self) -> Result<(), String> {
        let mut ready = self.groups_ready.lock().await;
        if *ready {
            return Ok(());
        }
        let mut conn = self.conn().await?;
        for (stream, group) in [
            (&self.trigger_stream, &self.trigger_group),
            (&self.distill_stream, &self.distill_group),
        ] {
            let result: Result<RedisValue, redis::RedisError> = redis::cmd("XGROUP")
                .arg("CREATE")
                .arg(stream)
                .arg(group)
                .arg("0")
                .arg("MKSTREAM")
                .query_async(&mut conn)
                .await;
            if let Err(err) = result {
                let text = err.to_string();
                if !text.contains("BUSYGROUP") {
                    return Err(format!("XGROUP CREATE failed: {text}"));
                }
            }
        }
        *ready = true;
        Ok(())
    }
}

#[async_trait]
impl VcQueue for RedisVcQueue {
    async fn enqueue(
        &self,
        kind: VcQueueKind,
        entity_id: Uuid,
        payload: Value,
    ) -> Result<(), String> {
        let (stream, _) = self.stream_and_group(kind);
        let mut conn = self.conn().await?;
        let payload_text = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
        let result: Result<String, redis::RedisError> = redis::cmd("XADD")
            .arg(stream)
            .arg("MAXLEN")
            .arg("~")
            .arg(10_000)
            .arg("*")
            .arg("entity_id")
            .arg(entity_id.to_string())
            .arg("payload")
            .arg(payload_text)
            .query_async(&mut conn)
            .await;
        result
            .map(|_| ())
            .map_err(|e| format!("XADD {stream} failed: {e}"))
    }

    async fn read(
        &self,
        kind: VcQueueKind,
        consumer: &str,
        count: usize,
        block_ms: usize,
    ) -> Vec<VcQueueMessage> {
        if let Err(err) = self.ensure_groups().await {
            tracing::warn!(error = %err, "vc queue group init failed");
            return Vec::new();
        }
        let (stream, group) = self.stream_and_group(kind);
        let Ok(mut conn) = self.conn().await else {
            return Vec::new();
        };
        let reply: Result<RedisValue, redis::RedisError> = redis::cmd("XREADGROUP")
            .arg("GROUP")
            .arg(group)
            .arg(consumer)
            .arg("COUNT")
            .arg(count.max(1))
            .arg("BLOCK")
            .arg(block_ms)
            .arg("STREAMS")
            .arg(stream)
            .arg(">")
            .query_async(&mut conn)
            .await;
        match reply {
            Ok(value) => parse_xreadgroup_reply(&value),
            Err(err) => {
                tracing::debug!(error = %err, stream, "XREADGROUP failed");
                Vec::new()
            }
        }
    }

    async fn ack(&self, kind: VcQueueKind, id: &str) -> Result<(), String> {
        let (stream, group) = self.stream_and_group(kind);
        let mut conn = self.conn().await?;
        let _: RedisValue = redis::cmd("XACK")
            .arg(stream)
            .arg(group)
            .arg(id)
            .query_async(&mut conn)
            .await
            .map_err(|e| format!("XACK failed: {e}"))?;
        Ok(())
    }
}

/// Process-local fallback distributed lock (single worker instance).
#[derive(Default)]
pub struct MemoryContactLock {
    held: Mutex<HashMap<Uuid, String>>,
}

#[async_trait]
pub trait ContactLock: Send + Sync {
    async fn try_acquire(&self, contact_id: Uuid, owner: &str, ttl_secs: i64) -> bool;
    async fn release(&self, contact_id: Uuid, owner: &str);
}

#[async_trait]
impl ContactLock for MemoryContactLock {
    async fn try_acquire(&self, contact_id: Uuid, owner: &str, _ttl_secs: i64) -> bool {
        let mut held = self.held.lock().unwrap_or_else(|e| e.into_inner());
        if held.contains_key(&contact_id) {
            return false;
        }
        held.insert(contact_id, owner.to_string());
        true
    }

    async fn release(&self, contact_id: Uuid, owner: &str) {
        let mut held = self.held.lock().unwrap_or_else(|e| e.into_inner());
        if held.get(&contact_id).map(|o| o == owner).unwrap_or(false) {
            held.remove(&contact_id);
        }
    }
}

/// Redis lock `vc:lock:{contact_id}` with `SET NX EX` + compare-and-delete.
pub struct RedisContactLock {
    client: redis::Client,
    prefix: String,
}

impl RedisContactLock {
    pub fn from_config(config: &Config) -> Result<Self, String> {
        let url = config
            .redis_url
            .as_deref()
            .ok_or_else(|| "REDIS_URL not set".to_string())?;
        let client = redis::Client::open(url).map_err(|e| format!("invalid REDIS_URL: {e}"))?;
        Ok(Self {
            client,
            prefix: "vc:lock:".to_string(),
        })
    }

    fn key(&self, contact_id: Uuid) -> String {
        format!("{}{contact_id}", self.prefix)
    }
}

#[async_trait]
impl ContactLock for RedisContactLock {
    async fn try_acquire(&self, contact_id: Uuid, owner: &str, ttl_secs: i64) -> bool {
        let Ok(mut conn) = self.client.get_multiplexed_async_connection().await else {
            return false;
        };
        let key = self.key(contact_id);
        let reply: Result<Option<String>, redis::RedisError> = redis::cmd("SET")
            .arg(&key)
            .arg(owner)
            .arg("NX")
            .arg("EX")
            .arg(ttl_secs.max(1))
            .query_async(&mut conn)
            .await;
        matches!(reply, Ok(Some(_)))
    }

    async fn release(&self, contact_id: Uuid, owner: &str) {
        let Ok(mut conn) = self.client.get_multiplexed_async_connection().await else {
            return;
        };
        let script = "if redis.call('get', KEYS[1]) == ARGV[1] then return redis.call('del', KEYS[1]) else return 0 end";
        let _: Result<i64, redis::RedisError> = redis::cmd("EVAL")
            .arg(script)
            .arg(1)
            .arg(self.key(contact_id))
            .arg(owner)
            .query_async(&mut conn)
            .await;
    }
}

/// Configured queue + per-contact lock pair.
pub type VcQueueAndLock = (Arc<dyn VcQueue>, Arc<dyn ContactLock>);

/// Builds the configured queue + lock pair (Redis when `REDIS_URL` is set,
/// otherwise Noop queue + process-local lock).
pub fn build_queue_and_lock(config: &Config) -> Result<VcQueueAndLock, String> {
    match &config.redis_url {
        Some(_) => Ok((
            Arc::new(RedisVcQueue::from_config(config)?),
            Arc::new(RedisContactLock::from_config(config)?),
        )),
        None => Ok((
            Arc::new(NoopVcQueue),
            Arc::new(MemoryContactLock::default()),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use redis::Value as V;

    #[test]
    fn parses_xreadgroup_reply_entries() {
        let id = Uuid::new_v4();
        let payload = serde_json::json!({"v": 1, "trigger_id": id});
        let reply = V::Array(vec![V::Array(vec![
            V::BulkString(b"zakchat:vc:trigger".to_vec()),
            V::Array(vec![V::Array(vec![
                V::BulkString(b"1700000000000-0".to_vec()),
                V::Array(vec![
                    V::BulkString(b"entity_id".to_vec()),
                    V::BulkString(id.to_string().into_bytes()),
                    V::BulkString(b"payload".to_vec()),
                    V::BulkString(payload.to_string().into_bytes()),
                ]),
            ])]),
        ])]);
        let parsed = parse_xreadgroup_reply(&reply);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].id, "1700000000000-0");
        assert_eq!(parsed[0].entity_id, id);
        assert_eq!(parsed[0].payload, payload);
    }

    #[test]
    fn parses_empty_nil_reply() {
        assert!(parse_xreadgroup_reply(&V::Nil).is_empty());
        assert!(parse_xreadgroup_reply(&V::Array(vec![])).is_empty());
    }

    #[tokio::test]
    async fn recording_queue_records_enqueue_and_ack() {
        let queue = RecordingVcQueue::new();
        let id = Uuid::new_v4();
        queue
            .enqueue(VcQueueKind::Trigger, id, serde_json::json!({"v": 1}))
            .await
            .unwrap();
        assert_eq!(queue.published().len(), 1);
        assert_eq!(queue.published()[0].0, VcQueueKind::Trigger);
        queue.ack(VcQueueKind::Trigger, "1-0").await.unwrap();
        assert_eq!(queue.acked(), vec!["1-0".to_string()]);
    }

    #[tokio::test]
    async fn memory_contact_lock_is_exclusive_until_released() {
        let lock = MemoryContactLock::default();
        let contact = Uuid::new_v4();
        assert!(lock.try_acquire(contact, "w1", 60).await);
        assert!(!lock.try_acquire(contact, "w2", 60).await);
        lock.release(contact, "w2").await;
        assert!(!lock.try_acquire(contact, "w2", 60).await);
        lock.release(contact, "w1").await;
        assert!(lock.try_acquire(contact, "w2", 60).await);
    }
}
