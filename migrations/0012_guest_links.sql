-- Links that let people without an account use one project, within limits. The
-- token is kept as is, so that the owner can copy the link again.
CREATE TABLE guest_links (
    id            TEXT PRIMARY KEY,
    project_id    TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    created_by    TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    token         TEXT NOT NULL UNIQUE,
    name          TEXT NOT NULL,
    can_view      BIGINT NOT NULL,
    can_add       BIGINT NOT NULL,
    can_change    BIGINT NOT NULL,
    can_complete  BIGINT NOT NULL,
    password_hash TEXT,
    enabled       BIGINT NOT NULL,
    expires_at    BIGINT,
    created_at    BIGINT NOT NULL,
    last_used_at  BIGINT
);
CREATE INDEX guest_links_project ON guest_links (project_id);
CREATE INDEX guest_links_user ON guest_links (created_by);

-- What guests did with recurring tasks, to be able to undo that. It isn't part
-- of anyone's statistics.
CREATE TABLE guest_completions (
    id           TEXT PRIMARY KEY,
    link_id      TEXT NOT NULL REFERENCES guest_links (id) ON DELETE CASCADE,
    task_id      TEXT NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    due_date     TEXT NOT NULL,
    -- The date it moved on to.
    next_date    TEXT NOT NULL,
    -- What it was like before, as JSON. See `ReopenDetails` in src/tasks.rs.
    done         TEXT NOT NULL,
    completed_at BIGINT NOT NULL
);
CREATE INDEX guest_completions_task ON guest_completions (task_id);
CREATE INDEX guest_completions_link ON guest_completions (link_id);

-- Who added a task without having an account. Empty if they didn't say.
ALTER TABLE tasks ADD COLUMN guest_name TEXT;
