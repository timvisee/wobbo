-- Invites can be used more than once.
ALTER TABLE invites ADD COLUMN max_uses BIGINT NOT NULL DEFAULT 1;
ALTER TABLE invites ADD COLUMN uses BIGINT NOT NULL DEFAULT 0;
