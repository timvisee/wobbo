-- Deleted tasks as JSON, along with their subtasks and comments, to be able to
-- undo deleting. Cleaned up after a while.
CREATE TABLE deleted_tasks (
    id         TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    data       TEXT NOT NULL,
    deleted_at BIGINT NOT NULL
);
CREATE INDEX deleted_tasks_time ON deleted_tasks (deleted_at);

-- Secret part of the address of the calendar feed.
ALTER TABLE users ADD COLUMN calendar_token_hash TEXT;
CREATE UNIQUE INDEX users_calendar ON users (calendar_token_hash);
