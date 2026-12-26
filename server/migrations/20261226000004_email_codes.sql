-- Email verification codes (register / reset_password) for Resend mail flow.
-- Only SHA-256 hashes of 6-digit codes are stored (never plaintext).
CREATE TYPE email_code_purpose AS ENUM ('register', 'reset_password');

CREATE TABLE email_codes (
  id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  email       text NOT NULL,
  purpose     email_code_purpose NOT NULL,
  code_hash   text NOT NULL,
  expires_at  timestamptz NOT NULL,
  attempts    integer NOT NULL DEFAULT 0,
  consumed_at timestamptz,
  ip          text,
  created_at  timestamptz NOT NULL DEFAULT now(),
  CONSTRAINT email_codes_email_lowercase CHECK (email = lower(btrim(email))),
  CONSTRAINT email_codes_attempts_range CHECK (attempts >= 0),
  CONSTRAINT email_codes_code_hash_len CHECK (char_length(code_hash) = 64)
);

CREATE INDEX email_codes_lookup_idx ON email_codes (email, purpose, created_at DESC, id DESC);
CREATE INDEX email_codes_rate_idx ON email_codes (email, created_at DESC);
CREATE INDEX email_codes_ip_rate_idx ON email_codes (ip, created_at DESC) WHERE ip IS NOT NULL;
