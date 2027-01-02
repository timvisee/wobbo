-- Given to someone by its previous owner, so it isn't a project that they made.
ALTER TABLE projects ADD COLUMN passed_on BIGINT NOT NULL DEFAULT 0;

-- For notifications about a project instead of a task.
ALTER TABLE notify_queue ADD COLUMN project_id TEXT REFERENCES projects (id) ON DELETE CASCADE;
CREATE INDEX notify_queue_project ON notify_queue (project_id);
