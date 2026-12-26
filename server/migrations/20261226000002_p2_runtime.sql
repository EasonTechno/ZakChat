-- P2 runtime additions (internal columns/indexes; docs/data-model.md tables unchanged).
-- Trigger retry/backoff + debounce scheduling and async distillation claiming.

ALTER TABLE vc_triggers
    ADD COLUMN available_at TIMESTAMPTZ NOT NULL DEFAULT now();

CREATE INDEX vc_triggers_claim_idx
    ON vc_triggers (status, available_at, created_at);

CREATE INDEX vc_triggers_contact_conv_created_idx
    ON vc_triggers (contact_id, conversation_id, created_at);

CREATE INDEX persona_distillations_pending_idx
    ON persona_distillations (status, created_at);

CREATE INDEX sandbox_sessions_active_idx
    ON sandbox_sessions (contact_id, status)
    WHERE status IN ('starting', 'running');
