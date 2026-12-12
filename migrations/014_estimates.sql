-- Estimates: how long a task should take, in whole minutes, so slate can
-- weigh what's planned against the hours there are. Empty means none yet.
--
-- do_on is the day he means to work on a task, apart from its due date.
-- Both sync like any other field.

ALTER TABLE tasks ADD COLUMN estimate INTEGER;
ALTER TABLE tasks ADD COLUMN do_on    TEXT;

CREATE INDEX tasks_do_on ON tasks (do_on);
