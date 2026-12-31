-- Syncing with other Wobbo servers, see src/sync/server.rs and src/sync/peer.rs.

-- Another Wobbo server, or nothing for the other app.
ALTER TABLE account_syncs ADD COLUMN address TEXT;
-- Which server that is, however it's reached.
ALTER TABLE account_syncs ADD COLUMN server TEXT;
-- What else the project there is synced with, as JSON, to not go around in circles.
ALTER TABLE sync_projects ADD COLUMN follows TEXT;

-- Identifies this server to others.
CREATE TABLE sync_server (
    id TEXT NOT NULL
);

-- When each task last changed, for servers that ask what is new.
CREATE TABLE sync_feed (
    task_id    TEXT PRIMARY KEY,
    -- Increases, and is about the time in milliseconds.
    seq        BIGINT NOT NULL,
    -- The project that it was moved out of the last time.
    moved_from TEXT
);
CREATE INDEX sync_feed_seq ON sync_feed (seq);

-- Changes that other servers sent, to not do them again.
CREATE TABLE sync_done (
    user_id   TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    change_id TEXT NOT NULL,
    result    TEXT NOT NULL,
    at        BIGINT NOT NULL,
    PRIMARY KEY (user_id, change_id)
);
CREATE INDEX sync_done_at ON sync_done (at);

-- People there, and who that is here if the user told.
CREATE TABLE sync_people (
    sync_id   TEXT NOT NULL REFERENCES account_syncs (id) ON DELETE CASCADE,
    remote_id TEXT NOT NULL,
    name      TEXT NOT NULL,
    email     TEXT,
    user_id   TEXT REFERENCES users (id) ON DELETE SET NULL,
    PRIMARY KEY (sync_id, remote_id)
);
CREATE INDEX sync_people_user ON sync_people (user_id);

-- Who is in which project there.
CREATE TABLE sync_members (
    sync_id TEXT NOT NULL REFERENCES account_syncs (id) ON DELETE CASCADE,
    project TEXT NOT NULL,
    person  TEXT NOT NULL,
    PRIMARY KEY (sync_id, project, person)
);
