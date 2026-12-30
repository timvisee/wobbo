-- Which task everything that was imported became, to not add it twice when the
-- same is imported again. Stays when the task is deleted, so it doesn't return.
CREATE TABLE imported_tasks (
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    -- What it was, see `source_of` in src/import.rs.
    source     TEXT NOT NULL,
    task_id    TEXT NOT NULL,
    -- 1 if it was completed there.
    done       BIGINT NOT NULL,
    PRIMARY KEY (project_id, source)
);
