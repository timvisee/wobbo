-- Tell other services when something changes, see src/webhooks.rs.
CREATE TABLE webhooks (
    id           TEXT PRIMARY KEY,
    user_id      TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name         TEXT NOT NULL,
    url          TEXT NOT NULL,
    -- To sign with, so this can't be a hash.
    secret       TEXT NOT NULL,
    -- Separated by spaces.
    events       TEXT NOT NULL,
    -- Otherwise limited to those in webhook_projects.
    all_projects BIGINT NOT NULL,
    enabled      BIGINT NOT NULL,
    -- Refused in a row. Too many turn it off, and problem says why.
    failures     BIGINT NOT NULL,
    problem      TEXT,
    created_at   BIGINT NOT NULL
);
CREATE INDEX webhooks_user ON webhooks (user_id);

CREATE TABLE webhook_projects (
    webhook_id TEXT NOT NULL REFERENCES webhooks (id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    PRIMARY KEY (webhook_id, project_id)
);
CREATE INDEX webhook_projects_project ON webhook_projects (project_id);

-- What to send, in order of ID, and what was sent recently.
CREATE TABLE webhook_deliveries (
    id          TEXT PRIMARY KEY,
    webhook_id  TEXT NOT NULL REFERENCES webhooks (id) ON DELETE CASCADE,
    project_id  TEXT REFERENCES projects (id) ON DELETE CASCADE,
    -- Stays the same when it is sent again.
    event_id    TEXT NOT NULL,
    event       TEXT NOT NULL,
    payload     TEXT NOT NULL,
    created_at  BIGINT NOT NULL,
    attempts    BIGINT NOT NULL,
    next_at     BIGINT NOT NULL,
    -- Delivered or given up. Without an error it was delivered.
    finished_at BIGINT,
    error       TEXT
);
CREATE INDEX webhook_deliveries_webhook ON webhook_deliveries (webhook_id, finished_at, id);
CREATE INDEX webhook_deliveries_project ON webhook_deliveries (project_id);

-- Filled by triggers while a change is being made, and turned into events right
-- before it is committed. See src/changes.rs.
CREATE TABLE task_changes (
    seq     BIGINT NOT NULL,
    task_id TEXT NOT NULL,
    kind    TEXT NOT NULL,
    data    TEXT NOT NULL
);
CREATE INDEX task_changes_seq ON task_changes (seq);
