-- ZakChat P1 initial schema, aligned with docs/data-model.md (PostgreSQL 16 + pgvector + pg_trgm).
CREATE EXTENSION IF NOT EXISTS vector;
CREATE EXTENSION IF NOT EXISTS pg_trgm;

-- Enums
CREATE EXTENSION IF NOT EXISTS vector;   -- pgvector：memories.embedding
CREATE EXTENSION IF NOT EXISTS pg_trgm;  -- 用户/好友/记忆内容模糊搜索

CREATE TYPE device_platform        AS ENUM ('android', 'ios', 'web');
CREATE TYPE push_provider          AS ENUM ('none', 'fcm', 'huawei', 'xiaomi', 'oppo', 'vivo', 'honor');
CREATE TYPE friendship_status      AS ENUM ('pending', 'accepted', 'rejected');
CREATE TYPE conversation_type      AS ENUM ('direct', 'group');
CREATE TYPE group_role             AS ENUM ('owner', 'admin', 'member');
CREATE TYPE message_source         AS ENUM ('user', 'impersonation', 'ai', 'system');
CREATE TYPE message_content_type   AS ENUM ('text', 'image', 'file', 'system');
CREATE TYPE attachment_purpose     AS ENUM ('chat_image', 'chat_file', 'avatar', 'moment_image');
CREATE TYPE attachment_status      AS ENUM ('pending', 'ready', 'deleted');
CREATE TYPE moment_visibility      AS ENUM ('friends', 'public');
CREATE TYPE memory_source          AS ENUM ('manual', 'impersonation', 'ai');
CREATE TYPE vc_group_reply_mode    AS ENUM ('mention_only', 'all');
CREATE TYPE policy_scope           AS ENUM ('default', 'friend');
CREATE TYPE vc_trigger_status      AS ENUM ('queued', 'running', 'succeeded', 'failed', 'skipped', 'cancelled');
CREATE TYPE vc_run_status          AS ENUM ('pending', 'running', 'succeeded', 'failed', 'cancelled');
CREATE TYPE vc_run_event_kind      AS ENUM ('status', 'thought', 'llm_request', 'llm_response', 'tool_call', 'tool_result', 'error', 'final');
CREATE TYPE distillation_status    AS ENUM ('pending', 'running', 'succeeded', 'failed');
CREATE TYPE sandbox_session_status AS ENUM ('starting', 'running', 'stopped', 'failed', 'removed');
CREATE TYPE sandbox_stop_reason    AS ENUM ('idle', 'manual', 'restart', 'contact_deleted', 'image_upgrade', 'error');
CREATE TYPE sandbox_log_stream     AS ENUM ('stdout', 'stderr', 'exec', 'pi', 'system');

-- 3.1.1 users
-- 3.1.1 users：真人 + 虚拟联系人统一表
CREATE TABLE users (
  id                   uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  rain_id              text NOT NULL,
  username             text,                       -- 虚拟联系人为 NULL
  email                text,                       -- 虚拟联系人为 NULL
  password_hash        text,                       -- Argon2id PHC 串；虚拟联系人为 NULL
  display_name         text NOT NULL,
  avatar_attachment_id uuid,                       -- FK 在 attachments 创建后补充
  bio                  text NOT NULL DEFAULT '',
  is_virtual           boolean NOT NULL DEFAULT false,
  owner_id             uuid REFERENCES users(id),  -- 仅虚拟联系人：创建者
  is_elite             boolean NOT NULL DEFAULT false,
  last_active_at       timestamptz,
  created_at           timestamptz NOT NULL DEFAULT now(),
  updated_at           timestamptz NOT NULL DEFAULT now(),
  deleted_at           timestamptz,                -- 软删墓碑（虚拟联系人/真人注销）
  CONSTRAINT users_rain_id_format CHECK (rain_id ~ '^[a-z0-9_]{4,24}$'),
  CONSTRAINT users_shape CHECK (
    (is_virtual = false AND owner_id IS NULL AND username IS NOT NULL AND password_hash IS NOT NULL)
    OR
    (is_virtual = true  AND owner_id IS NOT NULL AND username IS NULL AND password_hash IS NULL AND email IS NULL AND is_elite = false)
  ),
  CONSTRAINT users_owner_not_self CHECK (owner_id IS NULL OR owner_id <> id)
);
CREATE UNIQUE INDEX users_rain_id_key   ON users (rain_id);
CREATE UNIQUE INDEX users_username_key  ON users (lower(username)) WHERE username IS NOT NULL;
CREATE UNIQUE INDEX users_email_key     ON users (lower(email))    WHERE email IS NOT NULL;
CREATE INDEX users_display_name_trgm_idx ON users USING gin (lower(display_name) gin_trgm_ops);
CREATE INDEX users_owner_idx            ON users (owner_id) WHERE is_virtual = true;

-- 3.1.2 attachments 定义见 3.7；建表后补充：
-- ALTER TABLE users ADD CONSTRAINT users_avatar_fk FOREIGN KEY (avatar_attachment_id) REFERENCES attachments(id) ON DELETE SET NULL;


-- 3.7 attachments (created before tables referencing it)
CREATE TABLE attachments (
  id                uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  uploader_id       uuid NOT NULL REFERENCES users(id),
  purpose           attachment_purpose NOT NULL,
  bucket            text NOT NULL,
  object_key        text NOT NULL,
  original_filename text NOT NULL CHECK (char_length(original_filename) BETWEEN 1 AND 255),
  mime_type         text NOT NULL,
  size_bytes        bigint NOT NULL CHECK (size_bytes > 0),
  width             integer CHECK (width IS NULL OR width > 0),
  height            integer CHECK (height IS NULL OR height > 0),
  sha256            text CHECK (sha256 IS NULL OR sha256 ~ '^[0-9a-f]{64}$'),
  status            attachment_status NOT NULL DEFAULT 'pending',
  created_at        timestamptz NOT NULL DEFAULT now(),
  completed_at      timestamptz,
  deleted_at        timestamptz,
  CONSTRAINT attachments_bucket_object_key UNIQUE (bucket, object_key)
);
CREATE INDEX attachments_uploader_created_idx ON attachments (uploader_id, created_at DESC);
CREATE INDEX attachments_pending_idx ON attachments (created_at) WHERE status = 'pending';
CREATE INDEX attachments_ready_idx   ON attachments (id) WHERE status = 'ready';


-- users.avatar_attachment_id FK
ALTER TABLE users
  ADD CONSTRAINT users_avatar_fk FOREIGN KEY (avatar_attachment_id) REFERENCES attachments(id) ON DELETE SET NULL;

-- 3.1.3 devices + sessions
-- 3.1.3 devices：每台已登录设备；im_user_id 供实时通道路由
CREATE TABLE devices (
  user_id        uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  device_id      text NOT NULL CHECK (char_length(device_id) BETWEEN 8 AND 64),
  platform       device_platform NOT NULL DEFAULT 'android',
  name           text NOT NULL DEFAULT '',
  app_version    text NOT NULL DEFAULT '',
  im_user_id     text UNIQUE,                      -- u<uid32>d<dev12>，仅活跃设备有值
  push_provider  push_provider NOT NULL DEFAULT 'none',
  push_token     text,
  push_enabled   boolean NOT NULL DEFAULT false,
  last_seen_at   timestamptz,
  created_at     timestamptz NOT NULL DEFAULT now(),
  updated_at     timestamptz NOT NULL DEFAULT now(),
  revoked_at     timestamptz,
  PRIMARY KEY (user_id, device_id)
);
CREATE INDEX devices_user_active_idx ON devices (user_id) WHERE revoked_at IS NULL;
CREATE INDEX devices_push_idx        ON devices (user_id) WHERE push_enabled AND push_token IS NOT NULL AND revoked_at IS NULL;

-- 3.1.4 sessions：refresh token 链（轮换 + 重用检测）
CREATE TABLE sessions (
  id                 uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id            uuid NOT NULL,
  device_id          text NOT NULL,
  family_id          uuid NOT NULL,
  refresh_token_hash text NOT NULL,                -- SHA-256(refresh_token)，不存明文
  issued_at          timestamptz NOT NULL DEFAULT now(),
  expires_at         timestamptz NOT NULL,
  rotated_at         timestamptz,                  -- 已被轮换的时间
  revoked_at         timestamptz,
  revoked_reason     text,                         -- logout / rotated / reuse_detected / password_changed / device_removed
  replaced_by        uuid REFERENCES sessions(id),
  ip                 inet,
  user_agent         text,
  FOREIGN KEY (user_id, device_id) REFERENCES devices(user_id, device_id) ON DELETE CASCADE
);
CREATE UNIQUE INDEX sessions_refresh_hash_key ON sessions (refresh_token_hash);
CREATE INDEX sessions_user_device_idx ON sessions (user_id, device_id, issued_at DESC);
CREATE INDEX sessions_family_idx      ON sessions (family_id);

-- 3.2 friends & groups
-- 3.2.1 friendships：规范对 (least, greatest) 唯一；被拒绝后再申请复用原行
CREATE TABLE friendships (
  id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  requester_id  uuid NOT NULL REFERENCES users(id),
  addressee_id  uuid NOT NULL REFERENCES users(id),
  status        friendship_status NOT NULL DEFAULT 'pending',
  message       text CHECK (message IS NULL OR char_length(message) <= 100),
  auto_accepted boolean NOT NULL DEFAULT false,    -- true = 目标为虚拟联系人自动通过
  created_at    timestamptz NOT NULL DEFAULT now(),
  updated_at    timestamptz NOT NULL DEFAULT now(),
  responded_at  timestamptz,
  CONSTRAINT friendships_not_self CHECK (requester_id <> addressee_id)
);
CREATE UNIQUE INDEX friendships_pair_key ON friendships (least(requester_id, addressee_id), greatest(requester_id, addressee_id));
CREATE INDEX friendships_requester_idx ON friendships (requester_id, status, updated_at DESC);
CREATE INDEX friendships_addressee_idx ON friendships (addressee_id, status, updated_at DESC);

-- 3.2.2 groups：群资料；群会话在 conversations(group_id) 1:1
CREATE TABLE groups (
  id                   uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  name                 text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 64),
  avatar_attachment_id uuid REFERENCES attachments(id) ON DELETE SET NULL,
  owner_id             uuid NOT NULL REFERENCES users(id),
  announcement         text NOT NULL DEFAULT '' CHECK (char_length(announcement) <= 500),
  max_members          integer NOT NULL DEFAULT 500 CHECK (max_members BETWEEN 2 AND 1000),
  member_count         integer NOT NULL DEFAULT 0 CHECK (member_count >= 0),
  created_at           timestamptz NOT NULL DEFAULT now(),
  updated_at           timestamptz NOT NULL DEFAULT now(),
  deleted_at           timestamptz                 -- 解散软删
);
CREATE INDEX groups_owner_idx ON groups (owner_id);

-- 3.2.3 group_members：群成员与角色
CREATE TABLE group_members (
  group_id       uuid NOT NULL REFERENCES groups(id) ON DELETE CASCADE,
  user_id        uuid NOT NULL REFERENCES users(id),
  role           group_role NOT NULL DEFAULT 'member',
  group_nickname text CHECK (group_nickname IS NULL OR char_length(group_nickname) <= 32),
  invited_by     uuid REFERENCES users(id),
  joined_at      timestamptz NOT NULL DEFAULT now(),
  left_at        timestamptz,
  muted_until    timestamptz,
  updated_at     timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (group_id, user_id)
);
CREATE INDEX group_members_user_active_idx  ON group_members (user_id) WHERE left_at IS NULL;
CREATE INDEX group_members_group_active_idx ON group_members (group_id) WHERE left_at IS NULL;
CREATE UNIQUE INDEX group_members_one_owner_idx ON group_members (group_id) WHERE role = 'owner' AND left_at IS NULL;

-- 3.2.4 conversations：直接会话与群会话统一
CREATE TABLE conversations (
  id              uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  type            conversation_type NOT NULL,
  group_id        uuid UNIQUE REFERENCES groups(id),
  direct_key      text UNIQUE,                     -- least(u1,u2) || ':' || greatest(u1,u2)
  last_seq        bigint NOT NULL DEFAULT 0 CHECK (last_seq >= 0),
  last_message_id uuid,                            -- FK 在 messages 创建后补充（ON DELETE SET NULL）
  last_message_at timestamptz,
  created_at      timestamptz NOT NULL DEFAULT now(),
  updated_at      timestamptz NOT NULL DEFAULT now(),
  CONSTRAINT conversations_shape CHECK (
    (type = 'direct' AND direct_key IS NOT NULL AND group_id IS NULL)
    OR
    (type = 'group'  AND group_id IS NOT NULL AND direct_key IS NULL)
  ),
  CONSTRAINT conversations_id_group_key UNIQUE (id, group_id)  -- 供 messages 复合外键
);

-- 3.2.5 conversation_members：成员、已读游标、个人设置（置顶/免打扰/清空）
CREATE TABLE conversation_members (
  conversation_id    uuid NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
  user_id            uuid NOT NULL REFERENCES users(id),
  role               group_role NOT NULL DEFAULT 'member',
  last_read_seq      bigint NOT NULL DEFAULT 0 CHECK (last_read_seq >= 0),
  cleared_before_seq bigint NOT NULL DEFAULT 0 CHECK (cleared_before_seq >= 0),
  is_pinned          boolean NOT NULL DEFAULT false,
  is_muted           boolean NOT NULL DEFAULT false,
  joined_at          timestamptz NOT NULL DEFAULT now(),
  left_at            timestamptz,
  updated_at         timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (conversation_id, user_id)
);
CREATE INDEX conversation_members_user_active_idx ON conversation_members (user_id) WHERE left_at IS NULL;
CREATE INDEX conversation_members_conv_active_idx ON conversation_members (conversation_id) WHERE left_at IS NULL;

-- 3.3 messages
-- 3.3.1 messages：会话内 seq 单调递增；client_msg_id 幂等；group_id 追溯来源群
CREATE TABLE messages (
  id                  uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  conversation_id     uuid NOT NULL REFERENCES conversations(id),
  group_id            uuid,                        -- NULL=直接会话；否则=该群（复合 FK 保证与会话一致）
  seq                 bigint NOT NULL CHECK (seq > 0),
  client_msg_id       uuid NOT NULL,               -- 客户端幂等键；AI 回复 = run_id；系统消息=服务端 UUID
  sender_id           uuid REFERENCES users(id),   -- 仅 source='system' 为 NULL
  source              message_source NOT NULL,
  actor_id            uuid REFERENCES users(id),   -- impersonation=创建者；user=发送者；ai/system=NULL
  content_type        message_content_type NOT NULL,
  content             text,
  reply_to_message_id uuid REFERENCES messages(id),
  mention_user_ids    uuid[] NOT NULL DEFAULT '{}',
  meta                jsonb NOT NULL DEFAULT '{}'::jsonb,
  edited_at           timestamptz,
  deleted_at          timestamptz,                 -- 撤回
  created_at          timestamptz NOT NULL DEFAULT now(),
  CONSTRAINT messages_conv_group_fk FOREIGN KEY (conversation_id, group_id)
    REFERENCES conversations(id, group_id),
  CONSTRAINT messages_system_shape CHECK (
    (source = 'system') = (content_type = 'system')
    AND (source <> 'system' OR sender_id IS NULL)
    AND (source = 'system' OR sender_id IS NOT NULL)
  ),
  CONSTRAINT messages_content_shape CHECK (
    deleted_at IS NOT NULL
    OR (content_type = 'text'   AND content IS NOT NULL AND char_length(content) BETWEEN 1 AND 4000)
    OR (content_type IN ('image','file') AND (content IS NULL OR char_length(content) <= 500))
    OR (content_type = 'system' AND content IS NOT NULL)
  )
);
CREATE UNIQUE INDEX messages_conv_seq_key ON messages (conversation_id, seq);
CREATE UNIQUE INDEX messages_sender_client_msg_key ON messages (sender_id, client_msg_id) WHERE sender_id IS NOT NULL;
CREATE INDEX messages_group_created_idx ON messages (group_id, created_at DESC) WHERE group_id IS NOT NULL;
CREATE INDEX messages_sender_created_idx ON messages (sender_id, created_at DESC);
CREATE INDEX messages_mentions_gin_idx ON messages USING gin (mention_user_ids);
CREATE INDEX messages_impersonation_idx ON messages (sender_id, created_at) WHERE source = 'impersonation' AND deleted_at IS NULL;
CREATE INDEX messages_reply_to_idx ON messages (reply_to_message_id) WHERE reply_to_message_id IS NOT NULL;

ALTER TABLE conversations
  ADD CONSTRAINT conversations_last_message_fk FOREIGN KEY (last_message_id) REFERENCES messages(id) ON DELETE SET NULL;

-- 3.3.2 message_attachments：消息 ↔ 附件（position 0..8；一个附件全局仅属于一条消息）
CREATE TABLE message_attachments (
  message_id    uuid NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
  attachment_id uuid NOT NULL REFERENCES attachments(id),
  position      smallint NOT NULL CHECK (position BETWEEN 0 AND 8),
  PRIMARY KEY (message_id, attachment_id),
  CONSTRAINT message_attachments_pos_key UNIQUE (message_id, position),
  CONSTRAINT message_attachments_attachment_key UNIQUE (attachment_id)
);

-- 3.4 moments
CREATE TABLE moments (
  id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  author_id     uuid NOT NULL REFERENCES users(id),
  content       text NOT NULL DEFAULT '',
  visibility    moment_visibility NOT NULL DEFAULT 'friends',
  media_count   smallint NOT NULL DEFAULT 0 CHECK (media_count BETWEEN 0 AND 9),
  like_count    integer NOT NULL DEFAULT 0 CHECK (like_count >= 0),
  comment_count integer NOT NULL DEFAULT 0 CHECK (comment_count >= 0),
  created_at    timestamptz NOT NULL DEFAULT now(),
  updated_at    timestamptz NOT NULL DEFAULT now(),
  deleted_at    timestamptz,
  CONSTRAINT moments_nonempty CHECK (char_length(content) <= 2000 AND (char_length(content) > 0 OR media_count > 0))
);
CREATE INDEX moments_author_created_idx ON moments (author_id, created_at DESC, id DESC) WHERE deleted_at IS NULL;
CREATE INDEX moments_created_idx        ON moments (created_at DESC, id DESC) WHERE deleted_at IS NULL;

CREATE TABLE moments_media (
  id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  moment_id     uuid NOT NULL REFERENCES moments(id) ON DELETE CASCADE,
  attachment_id uuid NOT NULL REFERENCES attachments(id),
  position      smallint NOT NULL CHECK (position BETWEEN 0 AND 8),
  width         integer,
  height        integer,
  created_at    timestamptz NOT NULL DEFAULT now(),
  CONSTRAINT moments_media_pos_key UNIQUE (moment_id, position),
  CONSTRAINT moments_media_attachment_key UNIQUE (attachment_id)
);
CREATE INDEX moments_media_moment_idx ON moments_media (moment_id, position);

CREATE TABLE moment_likes (
  moment_id  uuid NOT NULL REFERENCES moments(id) ON DELETE CASCADE,
  user_id    uuid NOT NULL REFERENCES users(id),
  created_at timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (moment_id, user_id)
);
CREATE INDEX moment_likes_user_idx ON moment_likes (user_id, created_at DESC);

CREATE TABLE moment_comments (
  id                  uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  moment_id           uuid NOT NULL REFERENCES moments(id) ON DELETE CASCADE,
  author_id           uuid NOT NULL REFERENCES users(id),
  reply_to_comment_id uuid REFERENCES moment_comments(id),
  content             text NOT NULL DEFAULT '',
  created_at          timestamptz NOT NULL DEFAULT now(),
  deleted_at          timestamptz,
  CONSTRAINT moment_comments_content_shape CHECK (char_length(content) <= 500 AND (deleted_at IS NOT NULL OR char_length(content) > 0))
);
CREATE INDEX moment_comments_moment_idx ON moment_comments (moment_id, created_at ASC, id ASC);

-- 3.5 virtual contacts
-- 3.5.1 virtual_contacts：user_id 即 users.id（is_virtual=true）
CREATE TABLE virtual_contacts (
  user_id           uuid PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
  persona           text NOT NULL CHECK (char_length(persona) BETWEEN 1 AND 8000),
  distilled_persona text CHECK (distilled_persona IS NULL OR char_length(distilled_persona) <= 4000),
  tagline           text NOT NULL DEFAULT '' CHECK (char_length(tagline) <= 80),
  greeting          text NOT NULL DEFAULT '' CHECK (char_length(greeting) <= 500),
  group_reply_mode  vc_group_reply_mode NOT NULL DEFAULT 'mention_only',
  sandbox_image     text,                             -- 默认取全局 SANDBOX_IMAGE
  network_allowlist text[] NOT NULL DEFAULT '{}',     -- 在全局白名单之上追加的域名
  created_at        timestamptz NOT NULL DEFAULT now(),
  updated_at        timestamptz NOT NULL DEFAULT now()
);

-- 3.5.2 virtual_contact_policies：默认策略(scope=default) + 按好友覆盖(scope=friend)
CREATE TABLE virtual_contact_policies (
  id             uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  contact_id     uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  scope          policy_scope NOT NULL,
  friend_user_id uuid REFERENCES users(id),
  auto_reply     boolean,                             -- NULL=继承（仅 friend 允许 NULL）
  allow_tools    boolean,                             -- NULL=继承（仅 friend 允许 NULL）
  updated_by     uuid REFERENCES users(id),
  created_at     timestamptz NOT NULL DEFAULT now(),
  updated_at     timestamptz NOT NULL DEFAULT now(),
  CONSTRAINT vc_policies_scope_shape CHECK (
    (scope = 'default' AND friend_user_id IS NULL)
    OR (scope = 'friend' AND friend_user_id IS NOT NULL AND friend_user_id <> contact_id)
  ),
  CONSTRAINT vc_policies_default_values CHECK (
    scope <> 'default' OR (auto_reply IS NOT NULL AND allow_tools IS NOT NULL)
  )
);
CREATE UNIQUE INDEX vc_policies_default_key ON virtual_contact_policies (contact_id) WHERE scope = 'default';
CREATE UNIQUE INDEX vc_policies_friend_key  ON virtual_contact_policies (contact_id, friend_user_id) WHERE scope = 'friend';
CREATE INDEX vc_policies_contact_idx ON virtual_contact_policies (contact_id);

-- 3.5.3 memories：按 contact_id 全局唯一一份；无群/会话分区；物理删除（清空）
CREATE TABLE memories (
  id                     uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  contact_id             uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  content                text NOT NULL CHECK (char_length(content) BETWEEN 1 AND 1000),
  content_hash           text NOT NULL,               -- sha256(lower(trim(content)))
  source                 memory_source NOT NULL,
  importance             smallint NOT NULL DEFAULT 3 CHECK (importance BETWEEN 1 AND 5),
  source_message_id      uuid REFERENCES messages(id) ON DELETE SET NULL,
  source_conversation_id uuid REFERENCES conversations(id) ON DELETE SET NULL,
  source_group_id        uuid REFERENCES groups(id) ON DELETE SET NULL,  -- 仅追溯，不参与检索过滤
  created_by             uuid REFERENCES users(id) ON DELETE SET NULL,   -- manual=owner；ai/impersonation=NULL
  embedding              vector(1536),                -- 可空：无 embedding 时按 importance/recency 降级检索
  created_at             timestamptz NOT NULL DEFAULT now(),
  updated_at             timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX memories_contact_hash_key ON memories (contact_id, content_hash);
CREATE INDEX memories_contact_created_idx ON memories (contact_id, created_at DESC);
CREATE INDEX memories_contact_source_idx  ON memories (contact_id, source);
CREATE INDEX memories_contact_importance_idx ON memories (contact_id, importance DESC, created_at DESC);
CREATE INDEX memories_embedding_hnsw_idx ON memories USING hnsw (embedding vector_cosine_ops);

-- 3.5.4 persona_distillations：人格蒸馏任务与结果
CREATE TABLE persona_distillations (
  id             uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  contact_id     uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  requested_by   uuid NOT NULL REFERENCES users(id),
  mode           text NOT NULL DEFAULT 'preview' CHECK (mode IN ('preview', 'apply')),
  status         distillation_status NOT NULL DEFAULT 'pending',
  message_count  integer NOT NULL DEFAULT 0 CHECK (message_count >= 0),
  sample_hash    text,
  result_persona text CHECK (result_persona IS NULL OR char_length(result_persona) <= 4000),
  error_code     text,
  applied_at     timestamptz,
  applied_by     uuid REFERENCES users(id),
  created_at     timestamptz NOT NULL DEFAULT now(),
  started_at     timestamptz,
  finished_at    timestamptz
);
CREATE INDEX persona_distillations_contact_idx ON persona_distillations (contact_id, created_at DESC);

-- 3.5.5 vc_runs：一次 AI 推理（每个联系人同一时刻最多一个 running，DB 唯一索引兜底）
CREATE TABLE vc_runs (
  id                        uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  contact_id                uuid NOT NULL REFERENCES users(id),
  conversation_id           uuid NOT NULL REFERENCES conversations(id),
  group_id                  uuid,
  trigger_ids               uuid[] NOT NULL DEFAULT '{}',
  trigger_message_ids       uuid[] NOT NULL DEFAULT '{}',
  status                    vc_run_status NOT NULL DEFAULT 'pending',
  allow_tools_snapshot      boolean NOT NULL,
  auto_reply_snapshot       boolean NOT NULL,
  group_reply_mode_snapshot vc_group_reply_mode NOT NULL,
  model                     text,
  prompt_tokens             integer NOT NULL DEFAULT 0,
  completion_tokens         integer NOT NULL DEFAULT 0,
  output_message_id         uuid REFERENCES messages(id) ON DELETE SET NULL,
  error_code                text,
  error_message             text,
  created_at                timestamptz NOT NULL DEFAULT now(),
  started_at                timestamptz,
  finished_at               timestamptz,
  CONSTRAINT vc_runs_conv_group_fk FOREIGN KEY (conversation_id, group_id)
    REFERENCES conversations(id, group_id)
);
CREATE UNIQUE INDEX vc_runs_one_running_per_contact ON vc_runs (contact_id) WHERE status = 'running';
CREATE INDEX vc_runs_contact_created_idx ON vc_runs (contact_id, created_at DESC);
CREATE INDEX vc_runs_conversation_idx    ON vc_runs (conversation_id, created_at DESC);
CREATE INDEX vc_runs_output_message_idx  ON vc_runs (output_message_id) WHERE output_message_id IS NOT NULL;

-- 3.5.6 vc_triggers：触发任务与判定结果；同一 (消息, 联系人) 唯一
CREATE TABLE vc_triggers (
  id                 uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  contact_id         uuid NOT NULL REFERENCES users(id),
  conversation_id    uuid NOT NULL REFERENCES conversations(id),
  group_id           uuid,
  trigger_message_id uuid NOT NULL REFERENCES messages(id),
  sender_id          uuid NOT NULL REFERENCES users(id),
  status             vc_trigger_status NOT NULL DEFAULT 'queued',
  skip_reason        text,                            -- auto_reply_off / not_mentioned / message_recalled / message_source_not_user
  run_id             uuid REFERENCES vc_runs(id) ON DELETE SET NULL,
  attempt            smallint NOT NULL DEFAULT 0,
  error_code         text,
  created_at         timestamptz NOT NULL DEFAULT now(),
  updated_at         timestamptz NOT NULL DEFAULT now(),
  CONSTRAINT vc_triggers_message_contact_key UNIQUE (trigger_message_id, contact_id),
  CONSTRAINT vc_triggers_conv_group_fk FOREIGN KEY (conversation_id, group_id)
    REFERENCES conversations(id, group_id)
);
CREATE INDEX vc_triggers_contact_status_idx ON vc_triggers (contact_id, status, created_at);
CREATE INDEX vc_triggers_queued_idx ON vc_triggers (created_at) WHERE status = 'queued';
CREATE INDEX vc_triggers_run_idx ON vc_triggers (run_id) WHERE run_id IS NOT NULL;

-- 3.5.7 vc_run_events：思考/调用日志（按 run 有序）
CREATE TABLE vc_run_events (
  run_id     uuid NOT NULL REFERENCES vc_runs(id) ON DELETE CASCADE,
  seq        integer NOT NULL CHECK (seq > 0),
  kind       vc_run_event_kind NOT NULL,
  payload    jsonb NOT NULL DEFAULT '{}'::jsonb,      -- 已脱敏：不含密钥/token；tool_call 含 args，tool_result 含 output（截断 32KB）
  created_at timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (run_id, seq)
);
CREATE INDEX vc_run_events_run_kind_idx ON vc_run_events (run_id, kind, seq);

-- 3.5.8 vc_audit_logs：控制面审计（策略变更、代发、清空记忆、蒸馏应用、删除、沙箱启停/exec）
CREATE TABLE vc_audit_logs (
  id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  contact_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  actor_id   uuid NOT NULL REFERENCES users(id),
  action     text NOT NULL,                           -- virtual_contact_created / updated / deleted / policy_updated / memory_created / memory_deleted / memory_clear / impersonation_sent / persona_distill_requested / persona_distill_apply / sandbox_start / sandbox_stop / sandbox_restart / sandbox_exec
  detail     jsonb NOT NULL DEFAULT '{}'::jsonb,
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX vc_audit_logs_contact_idx ON vc_audit_logs (contact_id, created_at DESC);

-- 3.5.9 sandbox_sessions / sandbox_logs
CREATE TABLE sandbox_sessions (
  id              uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  contact_id      uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  container_id    text,
  container_name  text NOT NULL,                      -- zakchat-vc-{contact_id}
  image           text NOT NULL,
  status          sandbox_session_status NOT NULL DEFAULT 'starting',
  stop_reason     sandbox_stop_reason,
  started_at      timestamptz NOT NULL DEFAULT now(),
  last_active_at  timestamptz NOT NULL DEFAULT now(),
  stopped_at      timestamptz,
  created_at      timestamptz NOT NULL DEFAULT now(),
  updated_at      timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX sandbox_sessions_one_active_per_contact ON sandbox_sessions (contact_id) WHERE status IN ('starting', 'running');
CREATE INDEX sandbox_sessions_contact_idx ON sandbox_sessions (contact_id, started_at DESC);

CREATE TABLE sandbox_logs (
  id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  contact_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  session_id uuid REFERENCES sandbox_sessions(id) ON DELETE SET NULL,
  run_id     uuid REFERENCES vc_runs(id) ON DELETE SET NULL,
  stream     sandbox_log_stream NOT NULL,
  content    text NOT NULL,                           -- 单条截断 8KB（exec 的 stdout/stderr 各截断 64KB 分条入库）
  exit_code  integer,
  exec_id    uuid,
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX sandbox_logs_contact_id_idx ON sandbox_logs (contact_id, id DESC);
CREATE INDEX sandbox_logs_session_idx    ON sandbox_logs (session_id, id);

-- 3.6 sync events
-- 3.6.1 sync_events：每用户有序事件流（事务外箱）；客户端按 (user_id, id) 增量拉取
CREATE TABLE sync_events (
  id              bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  user_id         uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  kind            text NOT NULL,
  entity_type     text NOT NULL,                      -- message / conversation / user / group / moment / comment / virtual_contact / run / sandbox
  entity_id       uuid,
  conversation_id uuid,
  payload         jsonb NOT NULL DEFAULT '{}'::jsonb,
  created_at      timestamptz NOT NULL DEFAULT now(),
  CONSTRAINT sync_events_kind_check CHECK (kind IN (
    'message.new', 'message.updated', 'message.deleted',
    'conversation.updated', 'conversation.removed', 'conversation.read',
    'friend.requested', 'friend.accepted', 'friend.rejected', 'friend.removed',
    'group.updated', 'group.dissolved', 'group.member.joined', 'group.member.left', 'group.member.updated',
    'moment.new', 'moment.deleted', 'moment.liked', 'moment.unliked', 'moment.comment.created', 'moment.comment.deleted',
    'virtual_contact.updated', 'virtual_contact.deleted',
    'virtual_contact.policy_updated', 'virtual_contact.memory.updated',
    'virtual_contact.run.updated', 'virtual_contact.sandbox.updated',
    'sync.reset'
  ))
);
CREATE INDEX sync_events_user_id_idx ON sync_events (user_id, id);
CREATE INDEX sync_events_created_idx ON sync_events (created_at);

