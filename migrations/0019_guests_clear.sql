-- Whether guests can delete what is checked off, to clean up a list, and
-- whether they see those tasks at all.
ALTER TABLE guest_links ADD COLUMN can_clear BIGINT NOT NULL DEFAULT 0;
ALTER TABLE guest_links ADD COLUMN show_done BIGINT NOT NULL DEFAULT 1;
