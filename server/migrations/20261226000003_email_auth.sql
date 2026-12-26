-- Email-first auth compatibility for users.
-- `20261226000001_init.sql` already creates users.email + users_email_key; this
-- migration is safe on both fresh and existing databases (IF NOT EXISTS), adds
-- users.avatar_url for PATCH /me avatar_url, and relaxes users_shape so an
-- email-only real user (username NULL) is valid while virtual users stay locked.

ALTER TABLE users ADD COLUMN IF NOT EXISTS email text;
ALTER TABLE users ADD COLUMN IF NOT EXISTS avatar_url text;

UPDATE users SET email = lower(btrim(email)) WHERE email IS NOT NULL AND email <> lower(btrim(email));

CREATE UNIQUE INDEX IF NOT EXISTS users_email_key ON users (lower(email)) WHERE email IS NOT NULL;

ALTER TABLE users DROP CONSTRAINT IF EXISTS users_shape;
ALTER TABLE users ADD CONSTRAINT users_shape CHECK (
  (is_virtual = false AND owner_id IS NULL AND (username IS NOT NULL OR email IS NOT NULL) AND password_hash IS NOT NULL)
  OR
  (is_virtual = true AND owner_id IS NOT NULL AND username IS NULL AND password_hash IS NULL AND email IS NULL AND is_elite = false)
);

ALTER TABLE users DROP CONSTRAINT IF EXISTS users_email_lowercase;
ALTER TABLE users ADD CONSTRAINT users_email_lowercase CHECK (
  email IS NULL OR (email = lower(btrim(email)) AND char_length(email) BETWEEN 3 AND 254)
);

ALTER TABLE users DROP CONSTRAINT IF EXISTS users_avatar_url_len;
ALTER TABLE users ADD CONSTRAINT users_avatar_url_len CHECK (
  avatar_url IS NULL OR char_length(avatar_url) BETWEEN 1 AND 2048
);
