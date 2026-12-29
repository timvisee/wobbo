-- What the columns of a display stand for, and which labels to show as JSON.
-- Without labels it shows every task.
ALTER TABLE wall_displays ADD COLUMN group_by TEXT NOT NULL DEFAULT 'person';
ALTER TABLE wall_displays ADD COLUMN labels TEXT NOT NULL DEFAULT '[]';
