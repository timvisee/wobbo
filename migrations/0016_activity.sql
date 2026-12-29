-- What happened to tasks, see src/activity.rs. There is no reference to the task
-- itself, as this has to outlive tasks that are in the trash.
CREATE TABLE activity (
    id         TEXT PRIMARY KEY,
    -- Where the task was at the time, which decides who can see this.
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    -- Empty for a summary of many tasks.
    task_id    TEXT,
    user_id    TEXT REFERENCES users (id) ON DELETE SET NULL,
    -- A name, for people without an account.
    guest      TEXT,
    at         BIGINT NOT NULL,
    kind       TEXT NOT NULL,
    -- What the task was called.
    content    TEXT NOT NULL,
    -- JSON, depends on the kind.
    changes    TEXT NOT NULL,
    -- Part of something larger, so only shown with the task itself.
    quiet      BIGINT NOT NULL
);
CREATE INDEX activity_project ON activity (project_id, at);
CREATE INDEX activity_task ON activity (task_id, at);
CREATE INDEX activity_user ON activity (user_id);

-- What is known about tasks from before this existed.
INSERT INTO activity (id, project_id, task_id, user_id, guest, at, kind, content, changes, quiet)
SELECT 'added-' || id, project_id, id, created_by, guest_name, created_at, 'added', content, '{}', 0 FROM tasks;

-- For the oldest ones, which use the ID of the task, it was never stored by whom.
INSERT INTO activity (id, project_id, task_id, user_id, at, kind, content, changes, quiet)
SELECT 'completed-' || c.id, t.project_id, t.id, CASE WHEN c.id = t.id THEN NULL ELSE c.user_id END,
    c.completed_at, 'completed', t.content, '{}', 0
FROM completions c JOIN tasks t ON t.id = c.task_id AND t.project_id = c.project_id;

INSERT INTO activity (id, project_id, task_id, guest, at, kind, content, changes, quiet)
SELECT 'completed-' || c.id, t.project_id, t.id, '', c.completed_at, 'completed', t.content, '{}', 0
FROM guest_completions c JOIN tasks t ON t.id = c.task_id;

INSERT INTO activity (id, project_id, task_id, user_id, at, kind, content, changes, quiet)
SELECT 'commented-' || c.id, t.project_id, t.id, c.user_id, c.created_at, 'commented', t.content, '{}', 0
FROM comments c JOIN tasks t ON t.id = c.task_id;
