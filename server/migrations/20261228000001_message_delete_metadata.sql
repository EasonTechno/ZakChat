-- 0.1.5: distinguish message recall (time-limited) from delete (sender/moderator)
-- and record the acting user. Both operations remain soft tombstones on the same
-- message row (`deleted_at` + content/meta cleared + attachment links removed).

ALTER TABLE messages ADD COLUMN IF NOT EXISTS delete_kind text;
ALTER TABLE messages ADD COLUMN IF NOT EXISTS deleted_by uuid;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'messages_delete_kind_check'
    ) THEN
        ALTER TABLE messages
            ADD CONSTRAINT messages_delete_kind_check
            CHECK (delete_kind IS NULL OR delete_kind IN ('recall', 'delete'));
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'messages_deleted_by_fkey'
    ) THEN
        ALTER TABLE messages
            ADD CONSTRAINT messages_deleted_by_fkey
            FOREIGN KEY (deleted_by) REFERENCES users(id) ON DELETE SET NULL;
    END IF;
END $$;

-- Legacy recalled rows (before this migration) are recalls.
UPDATE messages
SET delete_kind = 'recall'
WHERE deleted_at IS NOT NULL AND delete_kind IS NULL;

CREATE INDEX IF NOT EXISTS messages_deleted_by_idx ON messages (deleted_by)
    WHERE deleted_by IS NOT NULL;
