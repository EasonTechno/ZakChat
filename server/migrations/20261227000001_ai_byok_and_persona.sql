-- 0.1.3: user-level BYOK AI settings + immortal-skill 7-dim persona distillation
-- (auto re-distillation debounce queue, provider/model metadata, attempt count).

-- 1) user_ai_settings: one BYOK configuration per real user (shared by smart
--    suggestions, virtual contact replies and persona distillation).
--    `api_key_encrypted` is AES-256-GCM ciphertext (never plaintext).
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

-- 2) persona_distillations: structured 7-dim persona metadata + trigger source.
ALTER TABLE persona_distillations
  ADD COLUMN trigger_source text NOT NULL DEFAULT 'manual' CHECK (trigger_source IN ('manual', 'auto')),
  ADD COLUMN provider text,
  ADD COLUMN model text,
  ADD COLUMN attempt_count integer NOT NULL DEFAULT 0 CHECK (attempt_count >= 0);

CREATE INDEX persona_distillations_contact_status_idx
  ON persona_distillations (contact_id, status, created_at DESC);

-- 3) vc_persona_distill_jobs: per-contact debounce queue for automatic
--    re-distillation after new messages (due_at = last_message_at + window).
CREATE TABLE vc_persona_distill_jobs (
  contact_id uuid PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
  owner_id   uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  due_at     timestamptz NOT NULL,
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX vc_persona_distill_jobs_due_idx ON vc_persona_distill_jobs (due_at);
