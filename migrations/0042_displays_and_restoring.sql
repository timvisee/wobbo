-- Where the screen hangs. Filled in from the owner when it's shown, for those from before.
ALTER TABLE wall_displays ADD COLUMN timezone TEXT;
-- When someone signed in again in this browser with single sign-on, to confirm something.
ALTER TABLE sessions ADD COLUMN confirmed_at BIGINT;
ALTER TABLE oidc_flows ADD COLUMN confirms BIGINT NOT NULL DEFAULT 0;
-- When a backup was put back, which tells a running server.
ALTER TABLE server_options ADD COLUMN restored_at BIGINT;
