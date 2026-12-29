-- An overview of the day isn't about a single task, so what is sent can go
-- without one from now on. Neither database can change that in place with the
-- same words, so the queue moves to a new table.
CREATE TABLE notify_queue_new (
    id         TEXT PRIMARY KEY,
    target_id  TEXT NOT NULL REFERENCES notify_targets (id) ON DELETE CASCADE,
    -- Missing for an overview.
    task_id    TEXT REFERENCES tasks (id) ON DELETE CASCADE,
    comment_id TEXT REFERENCES comments (id) ON DELETE CASCADE,
    -- 'due', 'overview', 'assigned' or 'comment'.
    kind       TEXT NOT NULL,
    -- Empty for the first two, which are written when they are sent.
    title      TEXT NOT NULL,
    body       TEXT NOT NULL,
    -- The date and time that a reminder is for, or that of the overview.
    due        TEXT,
    created_at BIGINT NOT NULL,
    attempts   BIGINT NOT NULL,
    next_at    BIGINT NOT NULL
);
INSERT INTO notify_queue_new (id, target_id, task_id, comment_id, kind, title, body, due, created_at, attempts, next_at)
SELECT id, target_id, task_id, comment_id, kind, title, body, due, created_at, attempts, next_at FROM notify_queue;
DROP TABLE notify_queue;
ALTER TABLE notify_queue_new RENAME TO notify_queue;
CREATE INDEX notify_queue_target ON notify_queue (target_id, next_at);
CREATE INDEX notify_queue_task ON notify_queue (task_id);
CREATE INDEX notify_queue_comment ON notify_queue (comment_id);

-- The last overview of everyone, so that nobody gets one twice.
CREATE TABLE notify_overviews (
    user_id TEXT PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
    -- The date and time that it was for.
    due     TEXT NOT NULL
);
