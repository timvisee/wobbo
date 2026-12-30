-- Hands over signing in from the browser to an app on the same device. The app
-- exchanges the code for a session of its own.
CREATE TABLE app_codes (
    code_hash TEXT NOT NULL PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    -- The one in the browser. Ending it, such as with a new password, also ends this.
    session_hash TEXT NOT NULL REFERENCES sessions (token_hash) ON DELETE CASCADE,
    -- The hash of what only the app that asked for it knows.
    challenge TEXT NOT NULL,
    expires_at BIGINT NOT NULL
);
CREATE INDEX app_codes_by_user ON app_codes (user_id);
CREATE INDEX app_codes_by_session ON app_codes (session_hash);
