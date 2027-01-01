-- How a project looks for one of its members only. Empty for the same as everyone.
ALTER TABLE project_members ADD COLUMN own_look TEXT;
-- Whose own look a picture is for. Empty when everyone in the project sees it.
ALTER TABLE project_images ADD COLUMN user_id TEXT REFERENCES users (id) ON DELETE CASCADE;
