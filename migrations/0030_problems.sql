-- What goes wrong on the server itself, see src/problems.rs.
CREATE TABLE problems (
    name      TEXT PRIMARY KEY,
    title     TEXT NOT NULL,
    detail    TEXT NOT NULL,
    since     BIGINT NOT NULL,
    -- Null while it lasts.
    fixed_at  BIGINT,
    -- When administrators last got an email about it.
    mailed_at BIGINT
);
