-- 0.1.7: backfill global impersonation memories from existing creator
-- impersonation text messages (memories.source='impersonation').
-- Rule-based extraction mirrors the runtime path (text only, <=1000 chars,
-- content_hash = sha256(ascii-lower(trim(content)))), deduplicated through the
-- unique (contact_id, content_hash) index. AI replies/memories are untouched.
WITH src AS (
  SELECT
    m.id,
    m.sender_id,
    m.conversation_id,
    m.group_id,
    m.created_at,
    left(btrim(m.content), 1000) AS body
  FROM messages m
  WHERE m.source = 'impersonation'
    AND m.content_type = 'text'
    AND m.deleted_at IS NULL
    AND m.sender_id IS NOT NULL
    AND m.content IS NOT NULL
    AND btrim(m.content) <> ''
)
INSERT INTO memories (
  id, contact_id, content, content_hash, source, importance,
  source_message_id, source_conversation_id, source_group_id,
  created_by, created_at, updated_at
)
SELECT
  gen_random_uuid(),
  s.sender_id,
  s.body,
  encode(
    sha256(convert_to(
      translate(s.body, 'ABCDEFGHIJKLMNOPQRSTUVWXYZ', 'abcdefghijklmnopqrstuvwxyz'),
      'UTF8'
    )),
    'hex'
  ),
  'impersonation'::memory_source,
  4,
  s.id,
  s.conversation_id,
  s.group_id,
  NULL,
  s.created_at,
  s.created_at
FROM src s
ON CONFLICT (contact_id, content_hash) DO NOTHING;

-- Keep automatic impersonation memories bounded (same cap as runtime: 200 per contact).
DELETE FROM memories m
WHERE m.source = 'impersonation'
  AND m.id NOT IN (
    SELECT id FROM (
      SELECT id,
             row_number() OVER (
               PARTITION BY contact_id
               ORDER BY updated_at DESC, created_at DESC, id DESC
             ) AS rn
      FROM memories
      WHERE source = 'impersonation'
    ) ranked
    WHERE rn <= 200
  );
