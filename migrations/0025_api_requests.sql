-- Answers to requests with an Idempotency-Key, to give the same one when the
-- request is sent again. They are kept for a day.
CREATE TABLE api_requests (
    key_id     TEXT NOT NULL REFERENCES api_keys (id) ON DELETE CASCADE,
    -- A hash of what the client chose.
    name       TEXT NOT NULL,
    -- A hash of the request, to notice when it's a different one.
    request    TEXT NOT NULL,
    -- Empty while the request is being handled.
    status     BIGINT,
    response   TEXT,
    created_at BIGINT NOT NULL,
    PRIMARY KEY (key_id, name)
);
CREATE INDEX api_requests_time ON api_requests (created_at);
