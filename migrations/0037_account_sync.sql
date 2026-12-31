-- Keeps projects up to date with an account at another app, see src/sync.rs.
CREATE TABLE account_syncs (
    id           TEXT PRIMARY KEY,
    user_id      TEXT NOT NULL UNIQUE REFERENCES users (id) ON DELETE CASCADE,
    -- Encrypted, with a key that isn't in the database.
    token        TEXT NOT NULL,
    account_id   TEXT NOT NULL,
    account_name TEXT NOT NULL,
    -- Where to go on, which the other app tells. Nothing before the first time.
    cursor       TEXT,
    -- To load everything again after going on from there, for more projects.
    reload       BIGINT NOT NULL DEFAULT 0,
    -- Which way changes go. Only 'here' for now.
    direction    TEXT NOT NULL,
    -- Whether projects that are new there join.
    new_projects BIGINT NOT NULL,
    -- Whether what is deleted there goes to the trash here.
    deletes      BIGINT NOT NULL,
    -- How much was deleted, completed and overwritten here since a moment, as
    -- JSON. There is a limit for each day.
    toll         TEXT,
    toll_since   BIGINT NOT NULL DEFAULT 0,
    -- What goes over that limit, and what the user said is fine.
    asked        TEXT,
    confirmed    TEXT,
    -- Increases when the user changes something, to drop what was loaded before.
    version      BIGINT NOT NULL DEFAULT 0,
    -- 'on', 'paused' by the user, 'held' until they confirm, or 'failed'.
    state        TEXT NOT NULL,
    problem      TEXT,
    failures     BIGINT NOT NULL DEFAULT 0,
    -- Times in a row that nothing changed, to ask less often.
    quiet        BIGINT NOT NULL DEFAULT 0,
    next_at      BIGINT NOT NULL,
    -- Until when a server works on it, as there can be more than one.
    busy_until   BIGINT NOT NULL DEFAULT 0,
    synced_at    BIGINT,
    created_at   BIGINT NOT NULL
);
CREATE INDEX account_syncs_next ON account_syncs (state, next_at);

CREATE TABLE sync_projects (
    sync_id    TEXT NOT NULL REFERENCES account_syncs (id) ON DELETE CASCADE,
    remote_id  TEXT NOT NULL,
    included   BIGINT NOT NULL,
    -- Whether there was a project for it, which can be deleted by now.
    made       BIGINT NOT NULL DEFAULT 0,
    project_id TEXT REFERENCES projects (id) ON DELETE SET NULL,
    -- The name there, to notice when that changes.
    name       TEXT NOT NULL,
    PRIMARY KEY (sync_id, remote_id)
);
CREATE INDEX sync_projects_project ON sync_projects (project_id);

CREATE TABLE sync_sections (
    sync_id    TEXT NOT NULL REFERENCES account_syncs (id) ON DELETE CASCADE,
    remote_id  TEXT NOT NULL,
    section_id TEXT REFERENCES sections (id) ON DELETE SET NULL,
    name       TEXT NOT NULL,
    PRIMARY KEY (sync_id, remote_id)
);
CREATE INDEX sync_sections_section ON sync_sections (section_id);

-- The task can be gone, which has to be remembered to not add it again.
CREATE TABLE sync_tasks (
    sync_id   TEXT NOT NULL REFERENCES account_syncs (id) ON DELETE CASCADE,
    remote_id TEXT NOT NULL,
    task_id   TEXT NOT NULL,
    -- How it was there the last time, as JSON, to tell what changed since.
    base      TEXT NOT NULL,
    PRIMARY KEY (sync_id, remote_id)
);
CREATE INDEX sync_tasks_task ON sync_tasks (task_id);

-- Comments, with their text there to tell whether someone changed it here.
CREATE TABLE sync_comments (
    sync_id    TEXT NOT NULL REFERENCES account_syncs (id) ON DELETE CASCADE,
    remote_id  TEXT NOT NULL,
    comment_id TEXT NOT NULL,
    base       TEXT NOT NULL,
    PRIMARY KEY (sync_id, remote_id)
);

CREATE TABLE sync_log (
    id      TEXT PRIMARY KEY,
    sync_id TEXT NOT NULL REFERENCES account_syncs (id) ON DELETE CASCADE,
    at      BIGINT NOT NULL,
    text    TEXT NOT NULL
);
CREATE INDEX sync_log_sync ON sync_log (sync_id, id);
