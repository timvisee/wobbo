-- What a member calls a project, and the color that they gave it. Only they see it.
ALTER TABLE project_members ADD COLUMN own_name TEXT;
ALTER TABLE project_members ADD COLUMN own_color TEXT;
-- Whether others than the owner can change the name, color and look for everyone.
ALTER TABLE projects ADD COLUMN members_edit BIGINT NOT NULL DEFAULT 0;
