-- Whether a task's subtasks show without opening it first, on every device.
-- Off to start: a task shows how many are done, and opens to show them.

ALTER TABLE settings ADD COLUMN expand_subtasks INTEGER NOT NULL DEFAULT 0;
