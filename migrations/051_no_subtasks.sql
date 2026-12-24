-- There are no subtasks to show folded or not any more. tasks.parent_id
-- stays, always null: an app from before can still send one.

DELETE FROM changes WHERE entity = 'setting' AND field = 'expand_subtasks';
ALTER TABLE settings DROP COLUMN expand_subtasks;
