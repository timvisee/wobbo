-- Tasks can wait until a date, or until another task in the project is done.
-- Lists leave them out for as long as that takes.
ALTER TABLE tasks ADD COLUMN wait_until TEXT;
ALTER TABLE tasks ADD COLUMN waits_for TEXT REFERENCES tasks (id) ON DELETE SET NULL;
CREATE INDEX tasks_waits_for ON tasks (waits_for);

-- How each member wants to see the project, a JSON object that only the web
-- interface reads.
ALTER TABLE project_members ADD COLUMN view TEXT NOT NULL DEFAULT '{}';
