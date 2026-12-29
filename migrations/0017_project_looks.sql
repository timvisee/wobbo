-- How a project looks for everyone in it, as JSON. See src/look.rs.
ALTER TABLE projects ADD COLUMN look TEXT;

-- Pictures for the header. In the database, so that backups are complete. As
-- base64, because both databases store text the same way.
CREATE TABLE project_images (
    id         TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    data       TEXT NOT NULL,
    created_at BIGINT NOT NULL
);
CREATE INDEX project_images_project ON project_images (project_id);
