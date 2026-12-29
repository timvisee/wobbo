-- Where people get notifications while the app is closed, see src/notify.rs.
CREATE TABLE notify_targets (
    id           TEXT PRIMARY KEY,
    user_id      TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    -- The channel. 'ntfy', of which someone has at most one, or 'push' for a
    -- browser. Others can be added without changing this.
    kind         TEXT NOT NULL,
    url          TEXT NOT NULL,
    -- The access token for ntfy, or what to encrypt with for a browser.
    secret       TEXT NOT NULL,
    -- A browser gets nothing anymore once it is signed out.
    session_hash TEXT REFERENCES sessions (token_hash) ON DELETE CASCADE,
    -- Why the last one didn't arrive.
    problem      TEXT,
    created_at   BIGINT NOT NULL
);
CREATE INDEX notify_targets_user ON notify_targets (user_id);
CREATE INDEX notify_targets_url ON notify_targets (url);
CREATE INDEX notify_targets_session ON notify_targets (session_hash);

-- What still has to be sent, in order of ID.
CREATE TABLE notify_queue (
    id         TEXT PRIMARY KEY,
    target_id  TEXT NOT NULL REFERENCES notify_targets (id) ON DELETE CASCADE,
    task_id    TEXT NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    comment_id TEXT REFERENCES comments (id) ON DELETE CASCADE,
    -- 'due', 'assigned' or 'comment'.
    kind       TEXT NOT NULL,
    title      TEXT NOT NULL,
    body       TEXT NOT NULL,
    -- The date and time that a reminder is for.
    due        TEXT,
    created_at BIGINT NOT NULL,
    attempts   BIGINT NOT NULL,
    next_at    BIGINT NOT NULL
);
CREATE INDEX notify_queue_target ON notify_queue (target_id, next_at);
CREATE INDEX notify_queue_task ON notify_queue (task_id);
CREATE INDEX notify_queue_comment ON notify_queue (comment_id);

-- Reminders that were given, so that nobody gets one twice.
CREATE TABLE notify_reminded (
    user_id TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    task_id TEXT NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    due     TEXT NOT NULL,
    at      BIGINT NOT NULL,
    PRIMARY KEY (user_id, task_id, due)
);
CREATE INDEX notify_reminded_task ON notify_reminded (task_id);
CREATE INDEX notify_reminded_at ON notify_reminded (at);

-- A single row.
CREATE TABLE notify_server (
    id         BIGINT PRIMARY KEY,
    -- Until when it was checked which tasks are due.
    checked_at BIGINT NOT NULL,
    -- Proves to push services that it's always the same server. Made once, as
    -- browsers have to subscribe again when it changes.
    push_key   TEXT NOT NULL
);
INSERT INTO notify_server (id, checked_at, push_key) VALUES (1, 0, '');

CREATE INDEX tasks_timed ON tasks (due_date) WHERE due_time IS NOT NULL AND completed_at IS NULL;
