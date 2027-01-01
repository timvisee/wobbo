-- Links that show that an email address is someone's. Without a user it's for a new
-- account, which only exists once the link is used.
CREATE TABLE email_confirmations (
    token_hash TEXT PRIMARY KEY,
    user_id    TEXT REFERENCES users (id) ON DELETE CASCADE,
    email      TEXT NOT NULL,
    name       TEXT,
    invite     TEXT,
    expires_at BIGINT NOT NULL
);
CREATE INDEX email_confirmations_user ON email_confirmations (user_id);
