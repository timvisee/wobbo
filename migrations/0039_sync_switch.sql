-- Whether someone heard that administrators turned off syncing on the server.
ALTER TABLE account_syncs ADD COLUMN told_off BIGINT NOT NULL DEFAULT 0;
CREATE INDEX account_syncs_told ON account_syncs (told_off);
-- Since when new projects here are added there as well, or zero for not.
ALTER TABLE account_syncs ADD COLUMN new_there BIGINT NOT NULL DEFAULT 0;
-- To find what others in a project imported.
CREATE INDEX imports_key ON imports (key);
-- When administrators last got a notification about a problem, apart from emails.
ALTER TABLE problems ADD COLUMN told_at BIGINT;
