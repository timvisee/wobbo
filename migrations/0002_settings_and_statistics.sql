-- Preferences of the user, a JSON object that only the web interface reads.
ALTER TABLE users ADD COLUMN settings TEXT NOT NULL DEFAULT '{}';

-- Every time someone completed a task, for statistics. Recurring tasks have
-- many of these, and they outlive the task.
CREATE TABLE completions (
    id           TEXT PRIMARY KEY,
    user_id      TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    task_id      TEXT REFERENCES tasks (id) ON DELETE SET NULL,
    project_id   TEXT REFERENCES projects (id) ON DELETE SET NULL,
    due_date     TEXT,
    completed_at BIGINT NOT NULL
);
CREATE INDEX completions_user ON completions (user_id, completed_at);
CREATE INDEX completions_task ON completions (task_id);
CREATE INDEX completions_project ON completions (project_id);

-- Who completed older tasks wasn't stored, so this is the best guess.
INSERT INTO completions (id, user_id, task_id, project_id, due_date, completed_at)
SELECT t.id, COALESCE(t.assignee_id, t.created_by), t.id, t.project_id, t.due_date, t.completed_at
FROM tasks t LEFT JOIN tasks parent ON parent.id = t.parent_id
WHERE t.completed_at IS NOT NULL
  AND COALESCE(t.assignee_id, t.created_by) IS NOT NULL
  AND (parent.completed_at IS NULL OR parent.completed_at <> t.completed_at);
