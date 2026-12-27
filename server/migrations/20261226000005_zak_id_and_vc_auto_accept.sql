-- ZakChat 0.1.2:
-- 1) Rename `users.rain_id` -> `users.zak_id` (column, format constraint, unique index).
--    The API still accepts the legacy input alias `rain_id` for friend requests, but
--    all responses/docs/DB use ZakID (`zak_id`).
-- 2) Add `virtual_contact_policies.auto_accept_friends` (default scope, default false).
--    Virtual contact friend requests stay pending unless the owner opts into auto-accept.
-- Safe on existing databases (DO blocks) and additive for fresh replays (init keeps
-- the historical `rain_id` column and this migration renames it).

DO $$
BEGIN
    IF EXISTS (
        SELECT 1 FROM information_schema.columns
        WHERE table_schema = current_schema() AND table_name = 'users' AND column_name = 'rain_id'
    ) AND NOT EXISTS (
        SELECT 1 FROM information_schema.columns
        WHERE table_schema = current_schema() AND table_name = 'users' AND column_name = 'zak_id'
    ) THEN
        ALTER TABLE users RENAME COLUMN rain_id TO zak_id;
    END IF;
END $$;

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'users_rain_id_format') THEN
        ALTER TABLE users RENAME CONSTRAINT users_rain_id_format TO users_zak_id_format;
    END IF;
END $$;

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_class WHERE relkind = 'i' AND relname = 'users_rain_id_key')
       AND NOT EXISTS (SELECT 1 FROM pg_class WHERE relkind = 'i' AND relname = 'users_zak_id_key') THEN
        ALTER INDEX users_rain_id_key RENAME TO users_zak_id_key;
    END IF;
END $$;

ALTER TABLE virtual_contact_policies ADD COLUMN IF NOT EXISTS auto_accept_friends boolean;

UPDATE virtual_contact_policies
SET auto_accept_friends = false
WHERE scope = 'default' AND auto_accept_friends IS NULL;

ALTER TABLE virtual_contact_policies DROP CONSTRAINT IF EXISTS vc_policies_default_values;
ALTER TABLE virtual_contact_policies ADD CONSTRAINT vc_policies_default_values CHECK (
    scope <> 'default'
    OR (auto_reply IS NOT NULL AND allow_tools IS NOT NULL AND auto_accept_friends IS NOT NULL)
);

ALTER TABLE virtual_contact_policies DROP CONSTRAINT IF EXISTS vc_policies_friend_shape;
ALTER TABLE virtual_contact_policies ADD CONSTRAINT vc_policies_friend_shape CHECK (
    scope <> 'friend' OR auto_accept_friends IS NULL
);
