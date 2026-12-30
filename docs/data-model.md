# ZakChat 数据模型（P0）

> 状态：Draft v1.0（2026-12-26）｜数据库：PostgreSQL 16 + `pgvector` + `pg_trgm`｜迁移：`server/migrations/`
> 关联：[spec.md](spec.md)、[architecture.md](architecture.md)、[openapi.yaml](openapi.yaml)
>
> 约定：所有表位于 `public` schema；主键 UUID 默认 `gen_random_uuid()`，应用层写入 UUIDv7（时间有序）以便索引局部性；时间戳一律 `timestamptz`（UTC）；枚举用 PG 原生 ENUM（与 `openapi.yaml` / `spec.md` 完全同名同值）；除特别说明外不使用物理外键级联删除历史消息（历史不悬空）。

## 1. ER 图

```mermaid
erDiagram
    users ||--o{ devices : "has"
    users ||--o{ sessions : "has"
    users ||--o{ friendships : "requester/addressee"
    users ||--o{ attachments : "uploads"
    users ||--o{ conversation_members : "joins"
    conversations ||--o{ conversation_members : "has"
    conversations ||--o{ messages : "contains"
    users ||--o{ messages : "sender"
    groups ||--|| conversations : "group conversation"
    groups ||--o{ group_members : "has"
    users ||--o{ group_members : "joins"
    messages ||--o{ message_attachments : "attaches"
    attachments ||--o{ message_attachments : "used by"
    users ||--o{ moments : "authors"
    moments ||--o{ moments_media : "has"
    attachments ||--o{ moments_media : "used by"
    moments ||--o{ moment_likes : "liked by"
    users ||--o{ moment_likes : "gives"
    moments ||--o{ moment_comments : "has"
    users ||--o{ moment_comments : "writes"
    users ||--o| virtual_contacts : "is virtual profile"
    users ||--o{ virtual_contact_policies : "policy of contact"
    users ||--o{ memories : "global memory of contact"
    users ||--o{ persona_distillations : "distills"
    users ||--o| user_ai_settings : "byok ai config"
    users ||--o{ vc_persona_distill_jobs : "distill debounce"
    users ||--o{ vc_triggers : "trigger for contact"
    messages ||--o{ vc_triggers : "triggered by"
    users ||--o{ vc_runs : "runs for contact"
    vc_runs ||--o{ vc_run_events : "emits"
    messages ||--o| vc_runs : "output_message"
    users ||--o{ sandbox_sessions : "sandbox of contact"
    sandbox_sessions ||--o{ sandbox_logs : "logs"
    users ||--o{ sync_events : "per-user stream"
    users ||--o{ vc_audit_logs : "control-plane audit"
```

关系要点：

- **一个虚拟联系人 = 一行 `users`（`is_virtual=true`, `owner_id` 指向创建者）+ 一行 `virtual_contacts` + 若干 `virtual_contact_policies` + 若干 `memories`**。它不拥有 `devices` / `sessions`（不可登录）。
- **直接会话** `conversations(type='direct', direct_key)` 恰好两行 `conversation_members`（应用层保证；`direct_key = least(u1,u2) || ':' || greatest(u1,u2)`）；**群会话** `conversations(type='group', group_id)` 与 `groups` 1:1，成员镜像在 `conversation_members`（`role` 与 `group_members.role` 同步；`left_at`、`is_pinned/is_muted/last_read_seq/cleared_before_seq` 为会话维度）。
- **消息**通过 `messages.group_id` 追溯「在哪个群说的」（直接会话为 `NULL`），复合外键 `(conversation_id, group_id) → conversations(id, group_id)` 保证一致；记忆表同样保存 `source_group_id/source_conversation_id` 仅作追溯，**检索不分组**。
- **一条回复 = 一行 `messages`**：虚拟联系人 AI 回复 `sender_id=虚拟联系人, source='ai'`；创建者代发 `sender_id=虚拟联系人, source='impersonation', actor_id=创建者`；系统消息 `sender_id=NULL, source='system'`。

## 2. 扩展与 ENUM 类型

```sql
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
CREATE TYPE email_code_purpose    AS ENUM ('register', 'reset_password');
```

> ENUM 演进只允许 `ALTER TYPE ... ADD VALUE`（不删除、不复用旧值）；新增值需同步 `openapi.yaml` 与 `spec.md`。

## 3. 表定义（DDL）

### 3.1 用户与认证

```sql
-- 3.1.1 users：真人 + 虚拟联系人统一表
CREATE TABLE users (
  id                   uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  zak_id              text NOT NULL,
  username             text,                       -- 虚拟联系人为 NULL
  email                text,                       -- 虚拟联系人为 NULL
  password_hash        text,                       -- Argon2id PHC 串；虚拟联系人为 NULL
  display_name         text NOT NULL,
  avatar_attachment_id uuid,                       -- FK 在 attachments 创建后补充
  avatar_url           text,                       -- P2：PATCH /me avatar_url 直接设置（http/https；null 清除）
  bio                  text NOT NULL DEFAULT '',
  is_virtual           boolean NOT NULL DEFAULT false,
  owner_id             uuid REFERENCES users(id),  -- 仅虚拟联系人：创建者
  is_elite             boolean NOT NULL DEFAULT false,
  token_version        bigint NOT NULL DEFAULT 0, -- 0.1.10：改密/重置密码/注销递增；access JWT 携带 ver，不匹配立即 401 token_revoked
  last_active_at       timestamptz,
  created_at           timestamptz NOT NULL DEFAULT now(),
  updated_at           timestamptz NOT NULL DEFAULT now(),
  deleted_at           timestamptz,                -- 软删墓碑（虚拟联系人/真人注销）
  CONSTRAINT users_zak_id_format CHECK (zak_id ~ '^[a-z0-9_]{4,24}$'), -- 0.1.2: 由 rain_id 迁移（migration 005）
  CONSTRAINT users_shape CHECK (
    (is_virtual = false AND owner_id IS NULL AND (username IS NOT NULL OR email IS NOT NULL) AND password_hash IS NOT NULL)
    OR
    (is_virtual = true  AND owner_id IS NOT NULL AND username IS NULL AND password_hash IS NULL AND email IS NULL AND is_elite = false)
  ),
  CONSTRAINT users_owner_not_self CHECK (owner_id IS NULL OR owner_id <> id),
  CONSTRAINT users_email_lowercase CHECK (
    email IS NULL OR (email = lower(btrim(email)) AND char_length(email) BETWEEN 3 AND 254)
  ),
  CONSTRAINT users_avatar_url_len CHECK (
    avatar_url IS NULL OR char_length(avatar_url) BETWEEN 1 AND 2048
  )
);
CREATE UNIQUE INDEX users_zak_id_key   ON users (zak_id);
CREATE UNIQUE INDEX users_username_key  ON users (lower(username)) WHERE username IS NOT NULL;
CREATE UNIQUE INDEX users_email_key     ON users (lower(email))    WHERE email IS NOT NULL;
CREATE INDEX users_display_name_trgm_idx ON users USING gin (lower(display_name) gin_trgm_ops);
CREATE INDEX users_owner_idx            ON users (owner_id) WHERE is_virtual = true;

-- 3.1.2 attachments 定义见 3.7；建表后补充：
-- ALTER TABLE users ADD CONSTRAINT users_avatar_fk FOREIGN KEY (avatar_attachment_id) REFERENCES attachments(id) ON DELETE SET NULL;

**ZakID（0.1.2 品牌统一）**：`users.zak_id` 为唯一、可搜索的短 ID（`^[a-z0-9_]{4,24}$`），原字段名 `rain_id` 已由 migration `20261226000005_zak_id_and_vc_auto_accept.sql` 重命名，约束/索引同步为 `users_zak_id_format` / `users_zak_id_key`。API 响应/文档只输出 `zak_id`、路径为 `/api/v1/users/by-zak-id/{zak_id}`；历史兼容：`CreateFriendRequest` 仍接受输入别名 `rain_id`，路由 `/users/by-rain-id/{zak_id}` 保留为弃用别名。错误码 `rain_id_taken` 更名为 `zak_id_taken`。

**邮箱注册/登录与资料完成度（P2）**：`email` 列与 `users_email_key` 已在 `20261226000001_init.sql` 中定义；
`migration 20261226000003_email_auth.sql` 用 `ADD COLUMN IF NOT EXISTS`（email/avatar_url）、小写归一化回填、
`CREATE UNIQUE INDEX IF NOT EXISTS users_email_key`、`users_email_lowercase` / `users_avatar_url_len` 并重建
`users_shape`（真人账号允许 `username IS NULL` + `email IS NOT NULL`），同时兼容全新库与已初始化库。
- 注册：`POST /api/v1/auth/register` 同时接受 `email`（必填其一；trim + 小写；服务层校验主流邮箱域名白名单
  `AUTH_EMAIL_DOMAINS`，非白名单返回 400 `email_domain_not_allowed`；重复 409 `email_taken`）与旧 `username`；
  `display_name` 仅 email 路径可选（省略为空串）。
- 登录：`POST /api/v1/auth/login` 支持 `email`（大小写不敏感，按 `lower(email)` 查）、既有 `username`/`zak_id`；账号统一错误 401 `invalid_credentials`。
- 资料：`PATCH /api/v1/me` 支持 `display_name`、`bio`、`avatar_attachment_id` 与 `avatar_url`（附件与 URL 互斥，
  URL 仅 http/https ≤ 2048；`null` 清除头像）。`profile_completed = display_name 非空 AND 最终 avatar_url 非空` 为响应派生字段，
  不落库；仅 `register/login/refresh` 的 `user` 与 `/me`（SelfUser）返回 `email`/`profile_completed`，公开用户资料不返回。
- 邮箱验证码（`email_codes`，migration `20261226000004_email_codes.sql`）：6 位数字由 CSPRNG 生成，仅存 SHA-256；TTL 600s、单次消费、
  最多 5 次尝试；同邮箱 60s 冷却、每小时 ≤10 次、可选 IP（`X-Forwarded-For`/`X-Real-IP`）每小时 ≤30 次（超限 429 `rate_limited` +
  `Retry-After`/`details.retry_after`）。`register` 在 `MAIL_ENABLED=true` 时校验并消费 `register` 码；`reset_password`/`forgot`
  对不存在/虚拟/已注销邮箱写入不可投递的 decoy 行并返回与存在邮箱相同的 202 响应（防枚举，不调用 Resend）；`reset` 成功后
  `password_hash` 更新并吊销该用户全部 refresh-token `sessions`（`revoked_reason='password_reset'`）。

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
  ip                 inet,                         -- 0.1.10：登录/注册/刷新时取 X-Forwarded-For 首跳或 X-Real-IP（GET /me/devices 展示）
  user_agent         text,                         -- 0.1.10：登录/注册/刷新时的 User-Agent（≤512 字符；GET /me/devices 展示）
  FOREIGN KEY (user_id, device_id) REFERENCES devices(user_id, device_id) ON DELETE CASCADE
);
CREATE UNIQUE INDEX sessions_refresh_hash_key ON sessions (refresh_token_hash);
CREATE INDEX sessions_user_device_idx ON sessions (user_id, device_id, issued_at DESC);
CREATE INDEX sessions_family_idx      ON sessions (family_id);
```

**虚拟账号不可登录的实现不变量**：`users_shape` 约束保证 `is_virtual=true` 时 `username`、`email`、`password_hash` 为 `NULL`；登录查询按 `lower(email)`（含 `@`）、`lower(username)` 或 `zak_id` 命中后先判 `is_virtual` → 直接 403 `virtual_login_forbidden`；`POST /auth/refresh` 校验 session 所属用户 `is_virtual`（理论不可达，双保险）。

-- 3.1.5 email_codes：邮箱验证码与找回密码（Resend 发信；只存 SHA-256，10 分钟有效，单次消费，最多 5 次尝试）
CREATE TABLE email_codes (
  id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  email       text NOT NULL,                      -- 归一化小写邮箱（无 FK；reset 防枚举也会写入 decoy 行）
  purpose     email_code_purpose NOT NULL,        -- register | reset_password
  code_hash   text NOT NULL,                      -- SHA-256(6 位数字验证码)，不存明文
  expires_at  timestamptz NOT NULL,               -- created_at + 600s
  attempts    integer NOT NULL DEFAULT 0,         -- 校验失败次数；>=5 后返回 code_too_many_attempts
  consumed_at timestamptz,                        -- 成功校验后置位（单次消费）
  ip          text,                               -- 请求来源 IP（X-Forwarded-For / X-Real-IP，可选限流）
  created_at  timestamptz NOT NULL DEFAULT now(),
  CONSTRAINT email_codes_email_lowercase CHECK (email = lower(btrim(email))),
  CONSTRAINT email_codes_attempts_range CHECK (attempts >= 0),
  CONSTRAINT email_codes_code_hash_len CHECK (char_length(code_hash) = 64)
);
CREATE INDEX email_codes_lookup_idx  ON email_codes (email, purpose, created_at DESC, id DESC);
CREATE INDEX email_codes_rate_idx    ON email_codes (email, created_at DESC);
CREATE INDEX email_codes_ip_rate_idx ON email_codes (ip, created_at DESC) WHERE ip IS NOT NULL;
```

**user_ai_settings（0.1.3，migration `20261227000001_ai_byok_and_persona.sql`）**：用户级 BYOK 统一 AI 配置（一次配置，智能建议 / 虚拟联系人回复 / 人格蒸馏共用），主键 `user_id` 一人一行（仅真人账号；虚拟联系人不可登录）。`api_key_encrypted` 为 AES-256-GCM 密文（`v1:<base64(nonce)>:<base64(ciphertext+tag)>`，随机 12 字节 nonce，密钥由私有环境变量 `AI_CONFIG_SECRET` ≥32 字符经 SHA-256 派生；未配置时拒绝保存返回 503 `ai_config_secret_not_configured`）；`api_key_last4` 仅用于掩码展示；API/日志/错误永不含明文或密文 key。

```sql
-- 3.1.6 user_ai_settings：用户级 BYOK AI 配置（AES-256-GCM 加密存储）
CREATE TABLE user_ai_settings (
  user_id           uuid PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
  provider          text NOT NULL CHECK (provider IN ('openai', 'anthropic', 'deepseek', 'openrouter', 'custom')),
  base_url          text CHECK (base_url IS NULL OR char_length(base_url) <= 512),
  model             text NOT NULL CHECK (char_length(model) BETWEEN 1 AND 128),
  api_key_encrypted text NOT NULL CHECK (char_length(api_key_encrypted) >= 16),
  api_key_last4     text NOT NULL CHECK (char_length(api_key_last4) BETWEEN 1 AND 8),
  key_version       smallint NOT NULL DEFAULT 1 CHECK (key_version >= 1),
  created_at        timestamptz NOT NULL DEFAULT now(),
  updated_at        timestamptz NOT NULL DEFAULT now(),
  CONSTRAINT user_ai_settings_custom_url CHECK (provider <> 'custom' OR base_url IS NOT NULL)
);
```

### 3.2 好友与群组

```sql
-- 3.2.1 friendships：规范对 (least, greatest) 唯一；被拒绝后再申请复用原行
CREATE TABLE friendships (
  id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  requester_id  uuid NOT NULL REFERENCES users(id),
  addressee_id  uuid NOT NULL REFERENCES users(id),
  status        friendship_status NOT NULL DEFAULT 'pending',
  message       text CHECK (message IS NULL OR char_length(message) <= 100),
  auto_accepted boolean NOT NULL DEFAULT false,    -- true = 目标为虚拟联系人且 default policy auto_accept_friends=true 自动通过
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
  id                      uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  name                    text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 64),
  avatar_attachment_id    uuid REFERENCES attachments(id) ON DELETE SET NULL,
  owner_id                uuid NOT NULL REFERENCES users(id),
  announcement            text NOT NULL DEFAULT '' CHECK (char_length(announcement) <= 500),
  announcement_updated_at timestamptz,             -- 0.1.10：最近一次公告发布时间（清空公告置 NULL）
  max_members             integer NOT NULL DEFAULT 500 CHECK (max_members BETWEEN 2 AND 1000),
  member_count            integer NOT NULL DEFAULT 0 CHECK (member_count >= 0),
  group_no                text NOT NULL DEFAULT nextval('groups_group_no_seq')::text, -- 0.1.10：唯一 9 位数字群号
  join_mode               group_join_mode NOT NULL DEFAULT 'invite_only', -- 0.1.10：invite_only|approval|open
  searchable              boolean NOT NULL DEFAULT false, -- 0.1.10：可被 /groups/search 命中（视图 is_public 同值）
  welcome                 text NOT NULL DEFAULT '' CHECK (char_length(welcome) <= 500), -- 0.1.10：入群欢迎语
  mute_all                boolean NOT NULL DEFAULT false, -- 0.1.10：全员禁言开关（生效= mute_all AND (until IS NULL OR until > now)）
  mute_all_until          timestamptz,             -- 0.1.10：全员禁言到期时间（NULL=永久开启/未开启）
  created_at              timestamptz NOT NULL DEFAULT now(),
  updated_at              timestamptz NOT NULL DEFAULT now(),
  deleted_at              timestamptz                 -- 解散软删
);
CREATE SEQUENCE groups_group_no_seq START WITH 100000001; -- 迁移 20261230000002
CREATE UNIQUE INDEX groups_group_no_key ON groups (group_no);
CREATE INDEX groups_owner_idx ON groups (owner_id);
CREATE INDEX groups_searchable_idx ON groups (lower(name)) WHERE searchable = true AND deleted_at IS NULL;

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
-- 0.1.10：群主转让必须在同一事务内「先把原 owner 降为 admin（释放 one_owner_idx），再把目标升为 owner」；
-- 并同步 groups.owner_id 与 conversation_members.role。并发转让以 SELECT ... FOR UPDATE 串行化，失败方 409 owner_changed。
-- 全员禁言判定：role='member' 且 groups.mute_all AND (mute_all_until IS NULL OR mute_all_until > now)；owner/admin 豁免。

-- 3.2.3.1 group_announcements / group_announcement_acks（0.1.10 群公告历史与已读确认）
CREATE TYPE group_join_mode AS ENUM ('invite_only', 'approval', 'open');
CREATE TYPE group_join_request_status AS ENUM ('pending', 'approved', 'rejected');
CREATE TABLE group_announcements (
  id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  group_id     uuid NOT NULL REFERENCES groups(id) ON DELETE CASCADE,
  version      integer NOT NULL CHECK (version > 0),
  content      text NOT NULL CHECK (char_length(content) BETWEEN 1 AND 500),
  published_by uuid REFERENCES users(id),
  created_at   timestamptz NOT NULL DEFAULT now(),
  CONSTRAINT group_announcements_group_version_key UNIQUE (group_id, version)
);
CREATE INDEX group_announcements_group_created_idx ON group_announcements (group_id, created_at DESC, id DESC);
CREATE TABLE group_announcement_acks (
  announcement_id uuid NOT NULL REFERENCES group_announcements(id) ON DELETE CASCADE,
  user_id         uuid NOT NULL REFERENCES users(id),
  acked_at        timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (announcement_id, user_id)
);
CREATE INDEX group_announcement_acks_announcement_idx ON group_announcement_acks (announcement_id, acked_at);
-- 迁移回填：已有非空 groups.announcement 作为各群 version=1 的 group_announcements 行（published_by=owner_id）。
-- 发布者发布新版本时自动写入一条 ack（announcement_acked=true）；确认已读幂等（保留首次 acked_at）。
-- 未读计数 = 活跃成员数 - 该版本 ack 数（下限 0）。

-- 3.2.3.2 group_join_requests（0.1.10 加群申请与审批）
CREATE TABLE group_join_requests (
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
CREATE UNIQUE INDEX group_join_requests_pending_key ON group_join_requests (group_id, user_id) WHERE status = 'pending';
CREATE INDEX group_join_requests_group_status_idx ON group_join_requests (group_id, status, created_at DESC, id DESC);
CREATE INDEX group_join_requests_user_idx ON group_join_requests (user_id, created_at DESC);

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
```

### 3.3 消息与附件关联

```sql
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
  mention_all         boolean NOT NULL DEFAULT false, -- 0.1.10：@全体成员（仅群 owner/admin 的 user 消息可置 true；撤回/删除置 false）
  meta                jsonb NOT NULL DEFAULT '{}'::jsonb,
  edited_at           timestamptz,
  deleted_at          timestamptz,                 -- 撤回/删除（软墓碑）
  delete_kind         text CHECK (delete_kind IS NULL OR delete_kind IN ('recall','delete')),
                                                   -- 0.1.5：recall=限时撤回；delete=发送者/群主管理员删除
  deleted_by          uuid REFERENCES users(id) ON DELETE SET NULL, -- 0.1.5：执行撤回/删除的用户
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
```

**业务不变量（应用层 + 测试保证，不用触发器硬约束跨表枚举）**：

| 不变量 | SQL/校验点 |
|---|---|
| `source='user'` ⇒ 发送者 `is_virtual=false`；`source IN ('ai','impersonation')` ⇒ 发送者 `is_virtual=true` | 发送路径与写回路径校验 |
| `source='impersonation'` ⇒ `actor_id = users.owner_id(sender_id)` 且 `actor_id IS NOT NULL` | 代发接口校验 |
| `source='ai'` ⇒ `actor_id IS NULL`；`meta` 含 `run_id/model/latency_ms` | worker 写回 |
| `source='system'` ⇒ `meta->>'event'` 属于系统事件枚举（`group_created` 等） | 域服务枚举 |
| `seq` 分配：`UPDATE conversations SET last_seq = last_seq + 1 WHERE id=$1 RETURNING last_seq`（同事务行锁） | `zakchat-db::messages::alloc_seq` |
| 消息发送者必须是 `conversation_members.left_at IS NULL`（系统消息除外） | API 成员校验 |
| 撤回（`DELETE /conversations/{cid}/messages/{mid}`，发送者 120s 内或虚拟联系人创建者）与删除（`POST .../messages/{mid}/delete`，发送者随时 / 虚拟联系人创建者 / 群主或管理员）：`deleted_at=now()`、`delete_kind`（首次墓碑保留）、`deleted_by=操作者`、`content=NULL`、删除 `message_attachments` 行；DTO 返回 `deleted=true`、`content=null`、`attachments=[]`、`mentions=[]`、`meta={}`，并写入 `message.deleted` sync 事件（`payload={message, action, actor_id}`）；重复操作幂等 | 墓碑事务（`messages_content_shape` 已放行 `deleted_at` 非空）；迁移 `20261228000001_message_delete_metadata.sql` |
| 媒体内容访问：DTO `url` 为稳定地址 `{PUBLIC_BASE_URL}/api/v1/media/{attachment_id}/content?token=HMAC(...)`（`url_expires_at=null`）；`GET .../content` 通过 `token`（能力签名）、`Bearer`（上传者/会话活跃成员/动态可见性）或 **`purpose='avatar'` 公开访问**（无需 token/登录，缓存头 `public, max-age=604800, immutable`；非头像 `private`）后由 API 流式代理 MinIO；旧 `users.avatar_url` 若路径含 `/u/{uploader}/avatar/{attachment_id}/...` 则按需升级为稳定内容 URL | `services::media::get_content` / `services::user_summaries` / `storage::ObjectStorage::get_object`（`S3_INTERNAL_ENDPOINT`） |
| 客户端更新：服务端仅保留最新 APK（`<APP_RELEASES_DIR>/ZakChat-latest.apk` + `latest.json`），`GET /api/v1/app/latest` 返回 `{versionName, versionCode, apk_url, sha256, size, notes, published_at}`；新版本发布原子替换并删除旧包 | `services::app_release`；`infra/scripts/install-apk.sh` / `publish-apk.sh` |

### 3.4 朋友圈

```sql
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
```

### 3.5 虚拟联系人

```sql
-- 3.5.1 virtual_contacts：user_id 即 users.id（is_virtual=true）
CREATE TABLE virtual_contacts (
  user_id           uuid PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
  persona           text NOT NULL CHECK (char_length(persona) BETWEEN 1 AND 8000),
  distilled_persona text CHECK (distilled_persona IS NULL OR char_length(distilled_persona) <= 4000), -- 0.1.3: 七维人格 JSON 文本（immortal-skill）；手工 persona 不变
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
  auto_accept_friends boolean,                        -- 0.1.2：仅 default 必填，默认 false；true 时虚拟联系人好友申请自动通过
  auto_distill   boolean,                             -- 0.1.11：仅 default 必填，默认 false；true 时新消息/代发才入队 15s 去抖自动重蒸馏
  updated_by     uuid REFERENCES users(id),
  created_at     timestamptz NOT NULL DEFAULT now(),
  updated_at     timestamptz NOT NULL DEFAULT now(),
  CONSTRAINT vc_policies_scope_shape CHECK (
    (scope = 'default' AND friend_user_id IS NULL)
    OR (scope = 'friend' AND friend_user_id IS NOT NULL AND friend_user_id <> contact_id)
  ),
  CONSTRAINT vc_policies_default_values CHECK (
    scope <> 'default' OR (auto_reply IS NOT NULL AND allow_tools IS NOT NULL AND auto_accept_friends IS NOT NULL AND auto_distill IS NOT NULL)
  ),
  CONSTRAINT vc_policies_friend_shape CHECK (
    scope <> 'friend' OR (auto_accept_friends IS NULL AND auto_distill IS NULL)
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

-- 3.5.3.1 0.1.7 自动记忆来源约定：
--   * 创建者代发（messages.source='impersonation' AND content_type='text'）落库后规则式写入
--     memories(source='impersonation')：全局按 contact_id（source_group_id 仅追溯），content_hash 去重，
--     超长按 1000 字符切块，每 (contact_id, source) 最多保留最近 200 条；无需 BYOK key。
--   * AI 回复自动记忆与 memory_save 工具写入 memories(source='ai')（同样去重/限 200 条）。
--   * manual 仅由 POST .../memories 创建；回复 prompt 注入时来源标注为 [manual|impersonation|ai]；
--     人格蒸馏只读 source='impersonation' 的 memories，绝不读 ai/manual。
--   * 迁移 20261229000001_vc_memory_source_backfill.sql 回填历史 impersonation 文本消息。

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
  finished_at    timestamptz,
  trigger_source text NOT NULL DEFAULT 'manual' CHECK (trigger_source IN ('manual', 'auto')), -- 0.1.3：手动/新消息去抖自动
  provider       text,                            -- 0.1.3：本次蒸馏使用的 BYOK provider
  model          text,                            -- 0.1.3：本次蒸馏使用的模型
  attempt_count  integer NOT NULL DEFAULT 0 CHECK (attempt_count >= 0) -- 0.1.3：LLM 尝试次数（脏输出重试）
);
CREATE INDEX persona_distillations_contact_idx ON persona_distillations (contact_id, created_at DESC);
CREATE INDEX persona_distillations_contact_status_idx ON persona_distillations (contact_id, status, created_at DESC);

-- 3.5.4.1 vc_persona_distill_jobs：默认策略 auto_distill=true（0.1.11 起，默认 false）时，新消息落库后按联系人 15s 去抖的自动重蒸馏队列
CREATE TABLE vc_persona_distill_jobs (
  contact_id uuid PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
  owner_id   uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  due_at     timestamptz NOT NULL,                -- 最近一条新消息时间 + DISTILL_DEBOUNCE_MS（默认 15000ms）
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX vc_persona_distill_jobs_due_idx ON vc_persona_distill_jobs (due_at);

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
```

### 3.6 同步事件流

```sql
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
    'group.announcement.updated', 'group.announcement.acked',
    'group.join_request.created', 'group.join_request.approved', 'group.join_request.rejected',
    'moment.new', 'moment.deleted', 'moment.liked', 'moment.unliked', 'moment.comment.created', 'moment.comment.deleted',
    'virtual_contact.updated', 'virtual_contact.deleted',
    'virtual_contact.policy_updated', 'virtual_contact.memory.updated',
    'virtual_contact.run.updated', 'virtual_contact.sandbox.updated',
    'sync.reset'
  ))
);
CREATE INDEX sync_events_user_id_idx ON sync_events (user_id, id);
CREATE INDEX sync_events_created_idx ON sync_events (created_at);
```

**事件 payload 约定**（客户端只依赖以下结构，详见 `openapi.yaml` `SyncEvent` 与各 DTO）：

| `kind` | `entity_type` | `payload` 关键字段 |
|---|---|---|
| `message.new` / `message.updated` / `message.deleted` | `message` | `{ "message": Message }`（`message.deleted` 的 `message` 为 `deleted=true` 版本，`content=null`, `attachments=[]`） |
| `conversation.updated` / `conversation.removed` | `conversation` | `{ "conversation": Conversation }`；`removed` 带 `{ "conversation_id" }` |
| `conversation.read` | `conversation` | `{ "conversation_id", "user_id", "last_read_seq" }` |
| `friend.requested` / `accepted` / `rejected` / `removed` | `user` | `{ "friendship": Friendship }`（`removed` 带 `{ "user_id" }`） |
| `group.updated` / `group.dissolved` / `group.member.*` | `group` | `{ "group": Group, "member"?: GroupMember, "owner_id"?: uuid }`；系统消息通过 `message.new`（`message.source=system`, `content_type=system`, `meta.event=group_*`）广播 |
| `group.announcement.updated` | `group` | `{ "group_id", "group": Group, "announcement": GroupAnnouncement }`（发布新公告版本） |
| `group.announcement.acked` | `group` | `{ "group_id", "announcement_id", "user_id", "acked": true, "acked_at", "acked_count", "member_count", "unacked_count" }`（仅发给确认者） |
| `group.join_request.created` | `group` | `{ "group_id", "join_request": GroupJoinRequest }`（仅发群主/管理员） |
| `group.join_request.approved` / `rejected` | `group` | `{ "group_id", "join_request": GroupJoinRequest }`（仅发申请人） |
| `moment.new` / `moment.deleted` | `moment` | `{ "moment": Moment }`（`deleted` 带 `{ "moment_id" }`） |
| `moment.liked` / `moment.unliked` | `moment` | `{ "moment_id", "user_id", "like_count", "liked_by_me"? }`（`liked_by_me` 按接收者计算） |
| `moment.comment.created` / `deleted` | `comment` | `{ "moment_id", "comment": MomentComment, "comment_count" }` |
| `virtual_contact.updated` / `deleted` | `user` | `{ "virtual_contact": VirtualContact }`（`deleted` 带 `{ "contact_id", "deleted_at" }`；仅发好友/群成员/owner） |
| `virtual_contact.policy_updated` / `memory.updated` / `run.updated` / `sandbox.updated` | `virtual_contact` | 仅发 owner 的全部设备；`run.updated` 带 `{ "run": VcRun }`（不含事件明细，面板收到后拉 `/runs/{id}/events`） |
| `sync.reset` | `system` | `{ "reason": "cursor_expired" }`（保留） |

### 3.7 附件表（完整定义）

```sql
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

ALTER TABLE users
  ADD CONSTRAINT users_avatar_fk FOREIGN KEY (avatar_attachment_id) REFERENCES attachments(id) ON DELETE SET NULL;
```

> 建立顺序：`users` → `attachments` → `users_avatar_fk` → `devices` → `sessions` → `friendships` → `groups` → `conversations` → `group_members` → `conversation_members` → `messages` → `conversations_last_message_fk` → `message_attachments` → `moments`/`moments_media`/`moment_likes`/`moment_comments` → `virtual_contacts` → `virtual_contact_policies` → `memories` → `persona_distillations` → `vc_runs` → `vc_triggers` → `vc_run_events` → `vc_audit_logs` → `sandbox_sessions` → `sandbox_logs` → `sync_events`。
>
> 虚拟联系人相关表以 `users(id)` 为外键（应用层保证 `is_virtual=true`）；**墓碑清理时先删 `virtual_contacts`/`memories`/`policies`/`runs`/`triggers`/`sandbox_*`/`vc_audit_logs`，保留 `users` 行**，因此 `memories` 不设 `virtual_contacts` 外键、不依赖 `virtual_contacts` 存在。

## 4. 关键查询与索引对照

| 场景 | 查询模式 | 使用索引 |
|---|---|---|
| 会话列表 | 按 `conversation_members(user_id) WHERE left_at IS NULL` 取会话，join `conversations` 依 `is_pinned DESC, last_message_at DESC` 排序 | `conversation_members_user_active_idx` + `conversations` PK |
| 历史分页（拉更早） | `WHERE conversation_id=$1 AND seq < $before_seq AND deleted_at IS NULL ORDER BY seq DESC LIMIT $n` | `messages_conv_seq_key`（倒序扫描） |
| 增量补齐（会话内） | `WHERE conversation_id=$1 AND seq > $after_seq ORDER BY seq ASC LIMIT $n` | `messages_conv_seq_key` |
| 未读计数 | `SELECT COUNT(*) FROM messages WHERE conversation_id=$1 AND seq > $last_read_seq AND sender_id IS DISTINCT FROM $me AND deleted_at IS NULL` | `messages_conv_seq_key` |
| 同步拉取 | `WHERE user_id=$1 AND id > $cursor ORDER BY id ASC LIMIT $n` | `sync_events_user_id_idx` |
| 同步游标过期判断 | `SELECT MIN(id) FROM sync_events WHERE created_at >= now() - interval '30 days'` 与请求 cursor 比较（或按用户最早保留事件） | `sync_events_created_idx` |
| 找或建直接会话 | `INSERT ... ON CONFLICT (direct_key) DO NOTHING RETURNING ...`，冲突则 `SELECT` | `conversations_direct_key_key` |
| 好友列表 | `(requester_id=$me OR addressee_id=$me) AND status='accepted'` | `friendships_requester_idx` / `friendships_addressee_idx` |
| 加好友幂等 | `ON CONFLICT (least, greatest)`（表达式唯一索引） | `friendships_pair_key` |
| 朋友圈 feed | 取好友 id 集合 → `moments WHERE deleted_at IS NULL AND ((author_id = ANY($friends) AND visibility='friends') OR visibility='public') AND (created_at, id) < ($cursor_ts, $cursor_id) ORDER BY created_at DESC, id DESC LIMIT $n` | `moments_created_idx` + `moments_author_created_idx` |
| 点赞幂等 | `INSERT INTO moment_likes ... ON CONFLICT DO NOTHING`；若插入 1 行 → `UPDATE moments SET like_count = like_count + 1` 同事务 | `moment_likes` PK |
| 记忆全局检索 | `SELECT ... FROM memories WHERE contact_id=$1 ORDER BY (source='ai') ASC, importance DESC, created_at DESC, id DESC LIMIT 12`（创建者记忆优先于 AI 记忆，prompt 带来源标注；当前无 embedding 查询） | `memories_contact_created_idx` / `memories_contact_importance_idx` |
| 记忆去重 | `INSERT ... ON CONFLICT (contact_id, content_hash) DO NOTHING` | `memories_contact_hash_key` |
| 蒸馏语料 | `SELECT content FROM memories WHERE contact_id=$1 AND source='impersonation' ORDER BY created_at ASC, id ASC`（只读 impersonation 记忆；不读 ai/manual；历史消息已由迁移回填，清空后不再回退读取 messages） | `memories_contact_source_idx` + `memories_contact_hash_key` |
| 自动蒸馏去抖队列 | `DELETE FROM vc_persona_distill_jobs WHERE due_at <= now() ORDER BY due_at ASC LIMIT $n FOR UPDATE SKIP LOCKED RETURNING ...` | `vc_persona_distill_jobs_due_idx` |
| 用户 BYOK 配置 | `SELECT ... FROM user_ai_settings WHERE user_id=$1`；保存 `INSERT ... ON CONFLICT (user_id) DO UPDATE` | `user_ai_settings` PK |
| 待处理触发（兜底扫表） | `WHERE status='queued' AND created_at < now() - interval '5 seconds' ORDER BY created_at ASC LIMIT 100` | `vc_triggers_queued_idx` |
| 我的 Run 列表 | `WHERE contact_id=$1 ORDER BY created_at DESC, id DESC`（keyset 分页） | `vc_runs_contact_created_idx` |
| 思考日志分页 | `WHERE run_id=$1 AND seq > $after_seq ORDER BY seq ASC`（可加 `kind = ANY($kinds)`） | `vc_run_events` PK / `vc_run_events_run_kind_idx` |
| 沙箱日志增量 | `WHERE contact_id=$1 AND id > $after_id AND stream = ANY($streams) ORDER BY id ASC LIMIT $n` | `sandbox_logs_contact_id_idx` |
| 孤儿附件清理 | `WHERE status='pending' AND created_at < now() - interval '24 hours'` | `attachments_pending_idx` |
| 用户搜索 | `WHERE deleted_at IS NULL AND (zak_id = $q OR lower(display_name) LIKE '%'||lower($q)||'%')` | `users_zak_id_key` + `users_display_name_trgm_idx` |
| 群成员列表 | `WHERE group_id=$1 AND left_at IS NULL ORDER BY joined_at ASC` | `group_members_group_active_idx` |

## 5. 软删、墓碑与保留策略

| 实体 | 字段/动作 | 读行为 | 写行为 | 保留/清理 |
|---|---|---|---|---|
| 虚拟联系人（`users`） | `deleted_at = now()`；同事务：取消 `queued` 触发、`cancelled` 运行中 Run、`sandbox_sessions` 置 `removed`（容器销毁后） | 资料/好友/群成员/消息发送者仍解析为墓碑（`deleted_at` 非空 → 昵称 +「已注销」）；历史消息完整保留 | 发消息/加好友/代发/触发 → 409 `virtual_contact_deleted`（owner 写控制面同样 409）；群内写系统消息「虚拟联系人已注销」 | `deleted_at + 30 天` 后清理任务物理删除控制面数据：`memories`、`persona_distillations`、`vc_runs`（级联 `vc_run_events`）、`vc_triggers`、`sandbox_sessions`（级联/置空 `sandbox_logs`，日志一并删除）、`sandbox_logs`、`virtual_contact_policies`、`virtual_contacts`、`vc_audit_logs`；**`users` 行永久保留**（保证 `messages.sender_id` 不悬空：保留 `id/zak_id/display_name/avatar_attachment_id/is_virtual/owner_id/deleted_at`） |
| 真人用户（`users`） | `deleted_at = now()` + 吊销全部 `sessions`/`devices` | 资料显示「已注销用户」；历史消息保留 | 登录 403 `account_disabled`；不可发送/被添加 | `users` 行保留（历史外键）；P3 可选匿名化 `username/email/password_hash`（需同步放宽 `users_shape` 真人分支） |
| 群（`groups`） | `deleted_at = now()`；所有 `group_members.left_at=now()`、`conversation_members.left_at=now()`；写系统消息 | 历史可读；`GET /groups/{id}` 返回 `deleted_at` | 发消息 403 `group_dissolved`；成员/群操作 403 `group_dissolved` | 永久保留（历史） |
| 消息（`messages`） | `deleted_at = now()`；`content = NULL`；删除 `message_attachments` 行 | 返回 `deleted=true`、`content=null`、`attachments=[]`；列表占位 | 重复撤回幂等返回已删除态；不可回复已撤回消息 | 永久保留墓碑行 |
| 附件（`attachments`） | `status='deleted'`、`deleted_at=now()`；对象由 GC 任务删除 | 已绑定但被删的附件预留 `unavailable=true` | 不可再绑定 | 对象清理任务每日执行；行保留至关联消息/动态清理后硬删 |
| 朋友圈（`moments`） | `deleted_at = now()` | 不可见（feed 不返回；直接访问 404） | 点赞/评论 404 | 行永久保留（软删）；`moments_media` 行与附件 30 天后清理 |
| 评论（`moment_comments`） | `deleted_at = now()`、`content=''` | 返回 `deleted=true`，子评论保留 | 不可再回复/删除 | 永久保留墓碑行 |
| 记忆（`memories`） | **物理 `DELETE`**（清空全部/按来源/单条） | 清空后列表为空 | 可继续新增 | 立即删除；进行中 Run 的抽取若 `run.started_at < cleared_at` 则丢弃（`architecture.md` §6.5） |
| 好友关系（`friendships`） | 删除好友 = 物理 `DELETE`；拒绝保留 `status='rejected'` | 被拒后 `relationship=none`，可重新申请 | 拒绝后重申请复用原行 | 永久保留（仅当前对） |
| 设备/会话（`devices`/`sessions`） | `revoked_at = now()` | 设备列表不含已吊销 | 对应 token 401/403 | `sessions` 吊销后保留 90 天（≥ refresh 30 天有效期 + 重用检测窗口）再清理 |
| 触发器/Run/事件/沙箱日志 | 状态置位，不软删 | owner 可查 | 终态不可改 | 随联系人墓碑 30 天后清理；正常数据保留 90 天后按需归档 |
| 同步事件（`sync_events`） | — | — | — | `created_at < now() - 30 天` 定时分批删除；客户端 cursor 过旧报 409 `cursor_expired` |

## 6. 事务边界与一致性

| 操作 | 单事务包含 | 事务外（补偿） |
|---|---|---|
| 发消息（`POST /conversations/{id}/messages`） | 幂等检查（`sender_id, client_msg_id`）→ 成员/状态校验 → `UPDATE conversations SET last_seq=last_seq+1` → `INSERT messages` → `INSERT message_attachments` → `UPDATE conversations.last_message_*` → 每活跃成员 `INSERT sync_events(message.new)` → 触发判定并 `INSERT vc_triggers(queued/skipped)`（仅 `source='user'`） | 提交后：`XADD zakchat:realtime:outbox`、`XADD zakchat:vc:trigger`（失败由 worker 兜底扫表/重试补齐） |
| 撤回消息 | 权限/时间校验 → `UPDATE messages SET deleted_at=now(), content=NULL, mention_user_ids='{}', mention_all=false` → 关联 `attachments.status='deleted'`（保留 `message_attachments` 供按需判定）→ 活跃成员 `sync_events(message.deleted)` | 实时 outbox；best-effort 删除对象存储对象（0.1.9） |
| 群主转让 | 单事务：`SELECT owner_id FROM groups ... FOR UPDATE` → `UPDATE group_members SET role='admin' WHERE user_id=原 owner`（先释放 `group_members_one_owner_idx`）→ `UPDATE group_members SET role='owner' WHERE user_id=目标` → `UPDATE groups SET owner_id=目标` → 同步双方 `conversation_members.role` → 写系统消息 `group_owner_transferred` → `group.member.updated`/`group.updated` 同步 | 失败自动回滚；并发失败方 409 `owner_changed` |
| 全员禁言 / 群资料 | `PATCH /groups/{id}`（或 `POST .../mute-all`）→ 单条 `UPDATE groups`（name/avatar/announcement/公告时间/join_mode/searchable/welcome/mute_all/mute_all_until）→ 公告非空时新版本 `INSERT group_announcements`（发布者自动 ack）→ `group.updated` (+ `group.announcement.updated`) → 各变更系统消息 | 实时 outbox |
| 公告已读 | `INSERT group_announcement_acks ... ON CONFLICT DO NOTHING` → 读取原始 `acked_at` → `sync_events(group.announcement.acked → 确认者)` | 幂等 |
| 解散群 | `UPDATE groups SET deleted_at=now()` → 写系统消息 `group_dissolved` → 批量 `group_members.left_at=now()` + `conversation_members.left_at=now()` → `sync_events(group.dissolved)` 给原活跃成员 | 历史只读（成员仍可拉取消息/群详情）；发消息/群操作 403 `group_dissolved` |
| 注销账号 | `UPDATE users SET deleted_at=now(), token_version=token_version+1` + 吊销全部 `sessions`/`devices` → sidecar kick | OD-10 30 天墓碑清理为后续任务占位 |
| 改密 / 重置密码 | `UPDATE users SET password_hash=$new, token_version=token_version+1` → 改密吊销其他设备 sessions；重置密码吊销全部 sessions | 旧 access 立即 401 `token_revoked`；当前设备改密后可 refresh |
| 已读推进 | `UPDATE conversation_members SET last_read_seq=GREATEST(last_read_seq,$seq) WHERE conversation_id=$1 AND user_id=$2 AND $seq <= (SELECT last_seq ...)` → 若实际变化则写 `sync_events(conversation.read)` 给该用户全部设备 + 消息发送方设备 | 实时 outbox |
| 建群 | `INSERT groups` → `INSERT conversations(type=group, group_id)` → `INSERT group_members`（owner + members）→ `INSERT conversation_members` → 系统消息（`seq=1`）→ `sync_events(group.updated / conversation.updated / message.new)` 给全部成员 | 实时 outbox |
| 好友申请（虚拟联系人默认 pending） | 默认 `INSERT friendships(status='pending', auto_accepted=false)` → `sync_events(friend.requested)` 通知目标（虚拟联系人时同时通知创建者）；创建者通过 `POST /virtual-contacts/{id}/friend-requests/{request_id}/accept|reject` 审批（通过时创建直达会话）。仅当默认策略 `auto_accept_friends=true` 时 `INSERT(status='accepted', auto_accepted=true)` 并通知双方 `friend.accepted` | 实时 outbox |
| 发朋友圈 | `INSERT moments` → `INSERT moments_media`（校验附件 ready/归属/未占用）→ `sync_events(moment.new)` 给作者好友 + 作者自己 | 实时 outbox |
| 点赞 | `INSERT moment_likes ON CONFLICT DO NOTHING`；插入行数=1 → `UPDATE moments SET like_count = like_count + 1` → `sync_events(moment.liked)` 给作者与点赞者 | 实时 outbox |
| 虚拟联系人创建 | `INSERT users(is_virtual)` → `INSERT virtual_contacts` → `INSERT virtual_contact_policies(default)` → `INSERT friendships(owner↔contact, accepted)` → `INSERT vc_audit_logs` → `sync_events(virtual_contact.updated → owner)` | — |
| 虚拟联系人删除（墓碑） | `UPDATE users SET deleted_at=now()` → `UPDATE vc_triggers SET status='cancelled' WHERE status='queued'` → `UPDATE vc_runs SET status='cancelled' WHERE status IN ('pending','running')` → `UPDATE sandbox_sessions SET status='removed' WHERE status IN ('starting','running','stopped')` → 群系统消息 → `vc_audit_logs` → `sync_events(virtual_contact.deleted)` 给好友/群成员/owner | 销毁容器与卷；释放锁；丢弃队列中失效消息 |
| AI 回复写回（worker） | 二次策略校验 → `INSERT messages(source='ai', client_msg_id=run_id)`（冲突则复用已有）→ `UPDATE conversations.last_seq/...` → `INSERT sync_events(message.new)` → `UPDATE vc_runs(succeeded, output_message_id, tokens, finished_at)` → `UPDATE vc_triggers(succeeded, run_id)` → `UPDATE sandbox_sessions.last_active_at` | 实时 outbox；`XADD zakchat:vc:memory` |
| Run 领取（防并发） | `INSERT vc_runs(status='running')`（`vc_runs_one_running_per_contact` 冲突则延迟重试） | Redis 锁 `vc:lock:{contact_id}` 为第一道保护 |
| 记忆清空 | `DELETE FROM memories WHERE contact_id=$1 [AND source=$2] RETURNING id` → `INSERT vc_audit_logs(memory_clear)` → `sync_events(virtual_contact.memory.updated → owner)` | 写 Redis `vc:memory:cleared:{contact_id}=cleared_at`，通知抽取 worker 丢弃旧 Run |
| BYOK 配置保存 | `INSERT INTO user_ai_settings ... ON CONFLICT (user_id) DO UPDATE`（`api_key_encrypted` 密文 + `api_key_last4`） | 请求内完成 AES-256-GCM 加密；明文 key 仅在内存中用于一次模型调用 |
| 新消息触发自动蒸馏（去抖） | 消息落库提交后 `INSERT INTO vc_persona_distill_jobs ... ON CONFLICT (contact_id) DO UPDATE SET due_at=now()+debounce`（best-effort，失败仅告警不阻塞发消息） | 到点由 `DistillationWorker` 领取并创建 `trigger_source='auto'`、`mode='apply'` 的 `persona_distillations` |
| 蒸馏成功/应用 | `UPDATE persona_distillations(status='succeeded', result_persona=七维 JSON, provider, model, attempt_count, finished_at)`；`mode='apply'` 时 `UPDATE virtual_contacts.distilled_persona` + `applied_at/by` + `vc_audit_logs` + `sync_events` | 失败记录 `status='failed', error_code` 且**不修改** `virtual_contacts.distilled_persona`（保留旧人格） |
| 隔离级别 | 默认 `READ COMMITTED`；`/sync/bootstrap` 与资料快照用 `REPEATABLE READ`；`seq` 分配依赖 `UPDATE ... RETURNING` 行锁；Run 写回与撤回以 `SELECT ... FOR UPDATE` 校验触发消息状态 | — |

## 7. 迁移与容量

- 迁移文件命名：`server/migrations/0001_init.sql`（本文件 §2–§3 全量 DDL，按 §3.7 末尾顺序建表）、后续按功能 `NNNN_<slug>.sql`；CI 在空库重放全部迁移并跑 `sqlx prepare` 校验。
- 现有迁移：`20261226000001_init.sql`（26 表/20 ENUM）、`20261226000002_p2_runtime.sql`（`vc_triggers.available_at` 与索引）、`20261226000003_email_auth.sql`（email/avatar_url 兼容、约束与索引修复）、`20261226000004_email_codes.sql`（`email_code_purpose` ENUM 与 `email_codes` 表/索引）、`20261226000005_zak_id_and_vc_auto_accept.sql`（`users.zak_id` 重命名 + `virtual_contact_policies.auto_accept_friends`）、`20261227000001_ai_byok_and_persona.sql`（`user_ai_settings`、`persona_distillations` 扩展 `trigger_source/provider/model/attempt_count`、`vc_persona_distill_jobs` 去抖队列）、`20261228000001_message_delete_metadata.sql`（消息删除/撤回墓碑字段）、`20261229000001_vc_memory_source_backfill.sql`（0.1.7：历史 impersonation 文本消息回填为 `memories(source='impersonation')` 并裁剪至每联系人 200 条）、`20261230000001_media_security.sql`（0.1.9 媒体安全：`attachments(status, created_at)` 索引 + 已 tombstone 消息附件失效回填）、`20261230000002_group_ops_and_account_security.sql`（0.1.10 WP-1：`groups` 群号/加群模式/搜索/欢迎语/全员禁言/公告时间；`group_announcements`/`group_announcement_acks`/`group_join_requests`；`messages.mention_all`；`users.token_version`）、`20261230000003_vc_auto_distill.sql`（0.1.11：`virtual_contact_policies.auto_distill` 默认 false，旧 default 行回填 false，CHECK 约束更新）；均已包含在本仓库，空库按版本顺序执行（当前共 32 张业务表 + `_sqlx_migrations` = 33 张表）。
- 账户注销（`DELETE /api/v1/me/account`）：软删 `users.deleted_at` + 递增 `token_version` + 吊销全部 `sessions`/`devices`；OD-10 约定墓碑保留 30 天后物理清理，物理清理任务在 0.1.10 仅作代码注释/后续任务占位（不硬删，避免破坏历史消息/审计外键）。
- 分区评估：`sync_events`、`sandbox_logs`、`vc_run_events` 增长最快；P3 前单表 + 清理任务足够（预估 100 DAU、50 条消息/人/日 → `sync_events` 约 1.5 万行/日，30 天约 45 万行）；超过 5000 万行时按 `created_at` 月度分区。
- `memories.embedding` 维度：当前 `VECTOR(1536)`；若供应商 embedding 维度不同（1024/3072 等），在 P2 开工前按选定模型调整迁移，并增加 `embedding_model text` 记录维度来源，检索时按当前模型过滤。**待 owner 确认模型后定稿**。
- `pg_trgm` 仅用于 `users.display_name` 模糊搜索；消息/朋友圈全文检索不在 P0–P3 范围。
- 备份与恢复见 `architecture.md` §7.5；恢复演练要求：`pg_dump` 恢复到空实例后 `sqlx migrate info` 无 pending、`/readyz` 返回 200。
