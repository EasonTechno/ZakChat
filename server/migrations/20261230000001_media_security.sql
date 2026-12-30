-- Media security hardening (CONV-07 / MSG-09):
-- * Invalidates attachments referenced by already-tombstoned messages (safety
--   backfill for any lingering links; idempotent).
-- * Supports the periodic orphan cleanup worker (expired pending uploads and
--   unlinked message attachments older than MEDIA_ORPHAN_TTL_SECS).
UPDATE attachments a
SET status = 'deleted',
    deleted_at = COALESCE(a.deleted_at, NOW())
WHERE a.status <> 'deleted'
  AND EXISTS (
    SELECT 1
    FROM message_attachments ma
    JOIN messages m ON m.id = ma.message_id
    WHERE ma.attachment_id = a.id
      AND m.deleted_at IS NOT NULL
  );

CREATE INDEX IF NOT EXISTS attachments_status_created_idx
  ON attachments (status, created_at);
