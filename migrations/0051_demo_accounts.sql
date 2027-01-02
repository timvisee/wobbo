-- When a demo account is deleted. Empty for normal accounts.
ALTER TABLE users ADD COLUMN demo_until BIGINT;
CREATE INDEX users_demo ON users (demo_until);

-- To sign in to a demo account on another device. Works once.
CREATE TABLE demo_codes (
    user_id    TEXT PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
    code_hash  TEXT NOT NULL,
    expires_at BIGINT NOT NULL
);

-- What demo accounts did, which isn't kept for as long.
ALTER TABLE audit_log ADD COLUMN by_demo BIGINT NOT NULL DEFAULT 0;
