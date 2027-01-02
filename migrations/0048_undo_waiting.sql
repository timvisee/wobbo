-- What to go back to when a repeating task is reopened, as JSON. The user may not
-- have access to everything that waited for it.
ALTER TABLE completions ADD COLUMN before TEXT;
-- What a task waited for until someone changed that, to be able to undo it.
ALTER TABLE tasks ADD COLUMN waited_for TEXT;
