-- Leaves the tasks in it out of everything, like archived projects.
ALTER TABLE sections ADD COLUMN archived BIGINT NOT NULL DEFAULT 0;
