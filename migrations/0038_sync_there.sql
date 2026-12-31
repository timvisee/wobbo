-- Syncing changes to the other app as well, see src/sync/there.rs. The direction is
-- 'here', 'there' or 'both'.

-- Whether what goes to the trash here is deleted there.
ALTER TABLE account_syncs ADD COLUMN deletes_there BIGINT NOT NULL DEFAULT 0;
-- What is being sent, as JSON. It's stored first, to send exactly the same again
-- when we don't hear how it went.
ALTER TABLE account_syncs ADD COLUMN sending TEXT;
-- How much was sent, with a limit for each day, as JSON.
ALTER TABLE account_syncs ADD COLUMN sent TEXT;
-- How the task was here when both were the same, as JSON, to tell what changed.
ALTER TABLE sync_tasks ADD COLUMN seen TEXT;

-- Tasks that changed here and may have to be sent.
CREATE TABLE sync_queue (
    sync_id TEXT NOT NULL REFERENCES account_syncs (id) ON DELETE CASCADE,
    task_id TEXT NOT NULL,
    at      BIGINT NOT NULL,
    -- Whether this is about everything, instead of a change.
    first   BIGINT NOT NULL,
    PRIMARY KEY (sync_id, task_id)
);
CREATE INDEX sync_queue_at ON sync_queue (sync_id, at);

-- Tasks that were added there without hearing what their ID is.
CREATE TABLE sync_new (
    sync_id TEXT NOT NULL REFERENCES account_syncs (id) ON DELETE CASCADE,
    task_id TEXT NOT NULL,
    project TEXT NOT NULL,
    name    TEXT NOT NULL,
    seen    TEXT NOT NULL,
    PRIMARY KEY (sync_id, task_id)
);
