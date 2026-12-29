-- What happened that matters for security, by anyone. Replaces the log of what
-- administrators did. See src/audit.rs.
CREATE TABLE audit_log (
    -- In order of time.
    id         TEXT PRIMARY KEY,
    at         BIGINT NOT NULL,
    area       TEXT NOT NULL,
    -- The name and address stay readable when the account is gone or changes.
    user_id    TEXT REFERENCES users (id) ON DELETE SET NULL,
    user_name  TEXT NOT NULL,
    user_email TEXT NOT NULL,
    -- Empty for the command line.
    ip         TEXT NOT NULL,
    action     TEXT NOT NULL
);
INSERT INTO audit_log (id, at, area, user_id, user_name, user_email, ip, action)
SELECT l.id, l.at, 'server', l.user_id, l.user_name, COALESCE(u.email, ''), '', l.action
FROM admin_log l LEFT JOIN users u ON u.id = l.user_id;
DROP TABLE admin_log;
CREATE INDEX audit_log_at ON audit_log (at);
CREATE INDEX audit_log_area ON audit_log (area, id);
CREATE INDEX audit_log_user ON audit_log (user_id, id);

-- For servers with a lot of people.
CREATE INDEX users_name ON users (lower(name), id);
CREATE INDEX users_active ON users (COALESCE(last_active_at, 0), id);
CREATE INDEX sessions_expiry ON sessions (expires_at);
CREATE INDEX tasks_created ON tasks (created_at);
CREATE INDEX completions_time ON completions (completed_at);
CREATE INDEX activity_time ON activity (at);
