-- What administrators changed about the server, a JSON object. Everything else
-- comes from the configuration. See src/options.rs.
CREATE TABLE server_options (
    id    BIGINT PRIMARY KEY,
    value TEXT NOT NULL
);
INSERT INTO server_options (id, value) VALUES (1, '{}');

-- The last time that each background job ran, see src/jobs.rs.
CREATE TABLE jobs (
    name        TEXT PRIMARY KEY,
    started_at  BIGINT NOT NULL,
    -- Empty while it runs, or when the server stopped halfway.
    finished_at BIGINT,
    failed      BIGINT NOT NULL,
    message     TEXT NOT NULL
);

-- What administrators did.
CREATE TABLE admin_log (
    id        TEXT PRIMARY KEY,
    at        BIGINT NOT NULL,
    -- Stays readable when the account is gone. Empty for the command line.
    user_id   TEXT REFERENCES users (id) ON DELETE SET NULL,
    user_name TEXT NOT NULL,
    action    TEXT NOT NULL
);
CREATE INDEX admin_log_at ON admin_log (at);

-- Sessions end, this stays.
ALTER TABLE users ADD COLUMN last_active_at BIGINT;
UPDATE users SET last_active_at = (SELECT MAX(last_used_at) FROM sessions WHERE user_id = users.id);
