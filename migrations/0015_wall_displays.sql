-- Screens that show who does what, opened with a secret link.
CREATE TABLE wall_displays (
    id           TEXT PRIMARY KEY,
    user_id      TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    token        TEXT NOT NULL UNIQUE,
    name         TEXT NOT NULL,
    theme        TEXT NOT NULL,
    clock        TEXT NOT NULL,
    -- Otherwise limited to those in wall_display_projects.
    all_projects BIGINT NOT NULL,
    created_at   BIGINT NOT NULL,
    last_used_at BIGINT
);
CREATE INDEX wall_displays_user ON wall_displays (user_id);

CREATE TABLE wall_display_projects (
    display_id TEXT NOT NULL REFERENCES wall_displays (id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    PRIMARY KEY (display_id, project_id)
);
CREATE INDEX wall_display_projects_project ON wall_display_projects (project_id);
