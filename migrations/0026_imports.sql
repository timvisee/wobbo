-- What people imported before and where it went, to warn when they do it again.
-- The key says what it was, see web/src/lib/import.ts.
CREATE TABLE imports (
    user_id    TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    key        TEXT NOT NULL,
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    at         BIGINT NOT NULL,
    PRIMARY KEY (user_id, key, project_id)
);
CREATE INDEX imports_project ON imports (project_id);
