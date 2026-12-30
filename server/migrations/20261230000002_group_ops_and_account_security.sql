-- WP-1 (0.1.10): group ops + account security.
-- - groups: group_no / join_mode / searchable / welcome / mute_all / announcement_updated_at
-- - group_announcements + group_announcement_acks (announcement history / read receipts)
-- - group_join_requests (approval join flow)
-- - messages.mention_all (@all)
-- - users.token_version (immediate access-token revocation)

DO $$ BEGIN
  CREATE TYPE group_join_mode AS ENUM ('invite_only', 'approval', 'open');
EXCEPTION WHEN duplicate_object THEN NULL; END $$;

DO $$ BEGIN
  CREATE TYPE group_join_request_status AS ENUM ('pending', 'approved', 'rejected');
EXCEPTION WHEN duplicate_object THEN NULL; END $$;

-- ---------------------------------------------------------------------------
-- groups
-- ---------------------------------------------------------------------------
CREATE SEQUENCE IF NOT EXISTS groups_group_no_seq START WITH 100000001;

ALTER TABLE groups ADD COLUMN IF NOT EXISTS group_no text;
UPDATE groups SET group_no = nextval('groups_group_no_seq')::text WHERE group_no IS NULL;
ALTER TABLE groups ALTER COLUMN group_no SET DEFAULT nextval('groups_group_no_seq')::text;
ALTER TABLE groups ALTER COLUMN group_no SET NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS groups_group_no_key ON groups (group_no);

ALTER TABLE groups ADD COLUMN IF NOT EXISTS join_mode group_join_mode NOT NULL DEFAULT 'invite_only';
ALTER TABLE groups ADD COLUMN IF NOT EXISTS searchable boolean NOT NULL DEFAULT false;
ALTER TABLE groups ADD COLUMN IF NOT EXISTS welcome text NOT NULL DEFAULT '';
ALTER TABLE groups DROP CONSTRAINT IF EXISTS groups_welcome_len;
ALTER TABLE groups ADD CONSTRAINT groups_welcome_len CHECK (char_length(welcome) <= 500);
ALTER TABLE groups ADD COLUMN IF NOT EXISTS mute_all boolean NOT NULL DEFAULT false;
ALTER TABLE groups ADD COLUMN IF NOT EXISTS mute_all_until timestamptz;
ALTER TABLE groups ADD COLUMN IF NOT EXISTS announcement_updated_at timestamptz;

UPDATE groups
SET announcement_updated_at = updated_at
WHERE announcement <> '' AND announcement_updated_at IS NULL;

CREATE INDEX IF NOT EXISTS groups_searchable_idx
  ON groups (lower(name))
  WHERE searchable = true AND deleted_at IS NULL;

-- ---------------------------------------------------------------------------
-- group announcements + acks
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS group_announcements (
  id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  group_id     uuid NOT NULL REFERENCES groups(id) ON DELETE CASCADE,
  version      integer NOT NULL CHECK (version > 0),
  content      text NOT NULL CHECK (char_length(content) BETWEEN 1 AND 500),
  published_by uuid REFERENCES users(id),
  created_at   timestamptz NOT NULL DEFAULT now(),
  CONSTRAINT group_announcements_group_version_key UNIQUE (group_id, version)
);
CREATE INDEX IF NOT EXISTS group_announcements_group_created_idx
  ON group_announcements (group_id, created_at DESC, id DESC);

INSERT INTO group_announcements (group_id, version, content, published_by, created_at)
SELECT g.id, 1, g.announcement, g.owner_id, COALESCE(g.announcement_updated_at, g.updated_at)
FROM groups g
WHERE g.announcement <> ''
  AND NOT EXISTS (SELECT 1 FROM group_announcements a WHERE a.group_id = g.id);

CREATE TABLE IF NOT EXISTS group_announcement_acks (
  announcement_id uuid NOT NULL REFERENCES group_announcements(id) ON DELETE CASCADE,
  user_id         uuid NOT NULL REFERENCES users(id),
  acked_at        timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (announcement_id, user_id)
);
CREATE INDEX IF NOT EXISTS group_announcement_acks_announcement_idx
  ON group_announcement_acks (announcement_id, acked_at);

-- ---------------------------------------------------------------------------
-- group join requests
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS group_join_requests (
  id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  group_id    uuid NOT NULL REFERENCES groups(id) ON DELETE CASCADE,
  user_id     uuid NOT NULL REFERENCES users(id),
  status      group_join_request_status NOT NULL DEFAULT 'pending',
  message     text CHECK (message IS NULL OR char_length(message) <= 100),
  created_at  timestamptz NOT NULL DEFAULT now(),
  updated_at  timestamptz NOT NULL DEFAULT now(),
  reviewed_at timestamptz,
  reviewed_by uuid REFERENCES users(id)
);
CREATE UNIQUE INDEX IF NOT EXISTS group_join_requests_pending_key
  ON group_join_requests (group_id, user_id) WHERE status = 'pending';
CREATE INDEX IF NOT EXISTS group_join_requests_group_status_idx
  ON group_join_requests (group_id, status, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS group_join_requests_user_idx
  ON group_join_requests (user_id, created_at DESC);

-- ---------------------------------------------------------------------------
-- messages / users
-- ---------------------------------------------------------------------------
ALTER TABLE messages ADD COLUMN IF NOT EXISTS mention_all boolean NOT NULL DEFAULT false;
ALTER TABLE users ADD COLUMN IF NOT EXISTS token_version bigint NOT NULL DEFAULT 0;

-- ---------------------------------------------------------------------------
-- sync_events kind whitelist: allow the new WP-1 group event kinds
-- ---------------------------------------------------------------------------
ALTER TABLE sync_events DROP CONSTRAINT IF EXISTS sync_events_kind_check;
ALTER TABLE sync_events ADD CONSTRAINT sync_events_kind_check CHECK (kind IN (
  'message.new', 'message.updated', 'message.deleted',
  'conversation.updated', 'conversation.removed', 'conversation.read',
  'friend.requested', 'friend.accepted', 'friend.rejected', 'friend.removed',
  'group.updated', 'group.dissolved', 'group.member.joined', 'group.member.left', 'group.member.updated',
  'group.announcement.updated', 'group.announcement.acked',
  'group.join_request.created', 'group.join_request.approved', 'group.join_request.rejected',
  'moment.new', 'moment.deleted', 'moment.liked', 'moment.unliked', 'moment.comment.created', 'moment.comment.deleted',
  'virtual_contact.updated', 'virtual_contact.deleted',
  'virtual_contact.policy_updated', 'virtual_contact.memory.updated',
  'virtual_contact.run.updated', 'virtual_contact.sandbox.updated',
  'sync.reset'
));
