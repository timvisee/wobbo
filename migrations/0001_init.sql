-- This schema runs unchanged on PostgreSQL and SQLite. To keep it that way:
--   ids are UUIDv7 strings, flags are 0 or 1 (BIGINT), timestamps are unix milliseconds (BIGINT),
--   dates are 'YYYY-MM-DD' and times are 'HH:MM' text in the user's local time.

CREATE TABLE users (
    id            TEXT PRIMARY KEY,
    email         TEXT NOT NULL UNIQUE,
    name          TEXT NOT NULL,
    password_hash TEXT,
    oidc_subject  TEXT UNIQUE,
    is_admin      BIGINT NOT NULL,
    disabled      BIGINT NOT NULL,
    created_at    BIGINT NOT NULL
);

CREATE TABLE sessions (
    token_hash TEXT PRIMARY KEY,
    user_id    TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    expires_at BIGINT NOT NULL
);
CREATE INDEX sessions_user ON sessions (user_id);

CREATE TABLE password_resets (
    token_hash TEXT PRIMARY KEY,
    user_id    TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    expires_at BIGINT NOT NULL
);

-- Pending single sign-on round trips.
CREATE TABLE oidc_flows (
    state_hash    TEXT PRIMARY KEY,
    nonce         TEXT NOT NULL,
    pkce_verifier TEXT NOT NULL,
    link_user_id  TEXT REFERENCES users (id) ON DELETE CASCADE,
    return_to     TEXT NOT NULL,
    expires_at    BIGINT NOT NULL
);

CREATE TABLE projects (
    id         TEXT PRIMARY KEY,
    owner_id   TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name       TEXT NOT NULL,
    color      TEXT NOT NULL,
    is_inbox   BIGINT NOT NULL,
    archived   BIGINT NOT NULL,
    created_at BIGINT NOT NULL
);

-- Everyone with access to a project, including its owner. Ordering, favorites
-- and list/board layout are personal, so they live here.
CREATE TABLE project_members (
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    user_id    TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    position   BIGINT NOT NULL,
    favorite   BIGINT NOT NULL,
    layout     TEXT NOT NULL,
    PRIMARY KEY (project_id, user_id)
);
CREATE INDEX project_members_user ON project_members (user_id);

-- Single-use links. With a project the link grants access to that project.
CREATE TABLE invites (
    token        TEXT PRIMARY KEY,
    created_by   TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    project_id   TEXT REFERENCES projects (id) ON DELETE CASCADE,
    allow_signup BIGINT NOT NULL,
    expires_at   BIGINT NOT NULL
);

CREATE TABLE sections (
    id         TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    name       TEXT NOT NULL,
    position   BIGINT NOT NULL
);
CREATE INDEX sections_project ON sections (project_id);

CREATE TABLE tasks (
    id           TEXT PRIMARY KEY,
    project_id   TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    section_id   TEXT REFERENCES sections (id) ON DELETE CASCADE,
    parent_id    TEXT REFERENCES tasks (id) ON DELETE CASCADE,
    content      TEXT NOT NULL,
    description  TEXT NOT NULL,
    priority     BIGINT NOT NULL,
    due_date     TEXT,
    due_time     TEXT,
    recurrence   TEXT,
    assignee_id  TEXT REFERENCES users (id) ON DELETE SET NULL,
    created_by   TEXT REFERENCES users (id) ON DELETE SET NULL,
    position     BIGINT NOT NULL,
    completed_at BIGINT,
    created_at   BIGINT NOT NULL
);
CREATE INDEX tasks_project ON tasks (project_id, completed_at);
CREATE INDEX tasks_parent ON tasks (parent_id);

CREATE TABLE task_labels (
    task_id TEXT NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    name    TEXT NOT NULL,
    PRIMARY KEY (task_id, name)
);

CREATE TABLE comments (
    id         TEXT PRIMARY KEY,
    task_id    TEXT NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    user_id    TEXT REFERENCES users (id) ON DELETE SET NULL,
    content    TEXT NOT NULL,
    created_at BIGINT NOT NULL
);
CREATE INDEX comments_task ON comments (task_id);
