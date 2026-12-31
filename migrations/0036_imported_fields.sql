-- What the fields of a task were at the last import, to tell later what
-- changed in the other app since. See `There::seen` in src/reimport.rs.
ALTER TABLE imported_tasks ADD COLUMN seen TEXT;
