-- Signing in with a code from an authenticator app after the password. Without
-- `enabled_at` it is still being set up.
CREATE TABLE two_step (
    user_id TEXT NOT NULL PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
    secret TEXT NOT NULL,
    enabled_at BIGINT,
    -- The period of the last code that was used, as each works once.
    last_step BIGINT NOT NULL
);

-- Those that were not used yet.
CREATE TABLE backup_codes (
    code_hash TEXT NOT NULL PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE
);
CREATE INDEX backup_codes_by_user ON backup_codes (user_id);
