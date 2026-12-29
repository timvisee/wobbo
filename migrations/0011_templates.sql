-- Projects and tasks to use again. The data is versioned JSON, made and used by
-- clients, see web/src/lib/templates.ts. Dates in it are relative to a day.
CREATE TABLE templates (
    id         TEXT PRIMARY KEY,
    user_id    TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name       TEXT NOT NULL,
    data       TEXT NOT NULL,
    updated_at BIGINT NOT NULL
);
CREATE INDEX templates_user ON templates (user_id);
