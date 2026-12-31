-- Which problem a notification is about, to take it away once that is solved.
ALTER TABLE notices ADD COLUMN problem TEXT;
UPDATE notices SET problem = kind WHERE kind IN ('sync', 'sync_off');
UPDATE notices SET problem = (SELECT MIN(p.name) FROM problems p
    WHERE notices.body LIKE p.title || '%') WHERE kind = 'problem';
-- These stayed until now.
DELETE FROM notices WHERE kind IN ('sync', 'sync_off')
    AND user_id NOT IN (SELECT user_id FROM account_syncs);
DELETE FROM notices WHERE kind = 'problem' AND (problem IS NULL
    OR problem IN (SELECT name FROM problems WHERE fixed_at IS NOT NULL));
CREATE INDEX notices_problem ON notices (problem) WHERE problem IS NOT NULL;
