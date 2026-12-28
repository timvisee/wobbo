-- To let people recognize their sessions.
ALTER TABLE sessions ADD COLUMN user_agent TEXT NOT NULL DEFAULT '';
ALTER TABLE sessions ADD COLUMN created_at BIGINT NOT NULL DEFAULT 0;
ALTER TABLE sessions ADD COLUMN last_used_at BIGINT NOT NULL DEFAULT 0;

-- Sessions last 90 days. When older ones were used last is unknown.
UPDATE sessions SET created_at = expires_at - 7776000000, last_used_at = expires_at - 7776000000;
