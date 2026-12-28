-- How each user wants to see a label. Labels work without, tasks just name them.
CREATE TABLE labels (
    user_id  TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name     TEXT NOT NULL,
    color    TEXT NOT NULL,
    favorite BIGINT NOT NULL,
    PRIMARY KEY (user_id, name)
);
CREATE INDEX task_labels_name ON task_labels (name);
