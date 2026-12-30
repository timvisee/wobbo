-- When a chore was last done should survive deleting the link it was done with,
-- and deleting and restoring the task. Neither database can change the
-- references in place with the same words, so this moves to a new table.
CREATE TABLE guest_completions_new (
    id           TEXT PRIMARY KEY,
    link_id      TEXT REFERENCES guest_links (id) ON DELETE SET NULL,
    -- Missing while the task is in the trash, like for `completions`.
    task_id      TEXT REFERENCES tasks (id) ON DELETE SET NULL,
    due_date     TEXT NOT NULL,
    -- The date it moved on to.
    next_date    TEXT NOT NULL,
    -- What it was like before, as JSON. See `ReopenDetails` in src/tasks.rs.
    done         TEXT NOT NULL,
    completed_at BIGINT NOT NULL
);
INSERT INTO guest_completions_new (id, link_id, task_id, due_date, next_date, done, completed_at)
SELECT id, link_id, task_id, due_date, next_date, done, completed_at FROM guest_completions;
DROP TABLE guest_completions;
ALTER TABLE guest_completions_new RENAME TO guest_completions;
CREATE INDEX guest_completions_task ON guest_completions (task_id);
CREATE INDEX guest_completions_link ON guest_completions (link_id);
