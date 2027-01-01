-- The same project at another app can be here more than once, see src/sync/twice.rs.

-- People who left a project or were removed, as syncing may not bring them back.
CREATE TABLE left_projects (
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    user_id    TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    PRIMARY KEY (project_id, user_id)
);
CREATE INDEX left_projects_user ON left_projects (user_id);

-- Someone wants to keep their own project next to the one of others.
CREATE TABLE kept_projects (
    user_id    TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    other_id   TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    PRIMARY KEY (user_id, project_id, other_id)
);
CREATE INDEX kept_projects_project ON kept_projects (project_id);
CREATE INDEX kept_projects_other ON kept_projects (other_id);

-- To find who else syncs the same.
CREATE INDEX sync_projects_remote ON sync_projects (remote_id);

-- Whether the user told who this is, or that it's nobody. Others are linked by themselves.
ALTER TABLE sync_people ADD COLUMN chosen BIGINT NOT NULL DEFAULT 0;
UPDATE sync_people SET chosen = 1 WHERE user_id IS NOT NULL;
