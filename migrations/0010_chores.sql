-- People who take turns doing a repeating task: a JSON list of user IDs, in
-- order. The assignee is the one whose turn it is.
ALTER TABLE tasks ADD COLUMN turns TEXT;
