-- What the panel with notifications shows, see src/notices.rs. This is apart
-- from what is sent to devices, which is gone once it arrived.
CREATE TABLE notices (
    -- In order of time.
    id         TEXT PRIMARY KEY,
    user_id    TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    -- 'due', 'assigned', 'turn', 'comment' or 'joined'.
    kind       TEXT NOT NULL,
    task_id    TEXT REFERENCES tasks (id) ON DELETE CASCADE,
    comment_id TEXT REFERENCES comments (id) ON DELETE CASCADE,
    -- Only when it isn't about a task, as those can move.
    project_id TEXT REFERENCES projects (id) ON DELETE CASCADE,
    -- Who did it. The name stays when the account is deleted, and is all there
    -- is for guests.
    actor_id   TEXT REFERENCES users (id) ON DELETE SET NULL,
    actor      TEXT,
    -- The start of a comment.
    body       TEXT NOT NULL,
    -- The date and time that the task was due.
    due        TEXT,
    at         BIGINT NOT NULL,
    read_at    BIGINT
);
CREATE INDEX notices_user ON notices (user_id, id);
CREATE INDEX notices_unread ON notices (user_id) WHERE read_at IS NULL;
CREATE INDEX notices_task ON notices (task_id);
CREATE INDEX notices_comment ON notices (comment_id);
CREATE INDEX notices_project ON notices (project_id);
CREATE INDEX notices_actor ON notices (actor_id);
CREATE INDEX notices_at ON notices (at);
