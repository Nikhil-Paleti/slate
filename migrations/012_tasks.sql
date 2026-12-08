-- Issues are called tasks now, everywhere: in the tables, their columns
-- and the change log that sync replays. Short ids (WRK-12) don't change.
--
-- Renaming keeps every row and its data; SQLite rewrites the indexes that
-- use a renamed column. Index names can't be renamed, so the ones named
-- after issues are dropped and made again under their new names.
--
-- The change log names each row's kind and field, so its `issue` rows and
-- the `issue_id` field of checklist items and time entries are renamed
-- too. Their seqs stay; the web app re-pulls everything once when it
-- moves to the new names.

ALTER TABLE issues RENAME TO tasks;
DROP INDEX issues_space_status;
DROP INDEX issues_project;
DROP INDEX issues_parent;
CREATE INDEX tasks_space_status ON tasks (space_id, status);
CREATE INDEX tasks_project ON tasks (project_id);
CREATE INDEX tasks_parent ON tasks (parent_id);

ALTER TABLE issue_counters RENAME TO task_counters;

ALTER TABLE checkitems RENAME COLUMN issue_id TO task_id;
DROP INDEX checkitems_issue;
CREATE INDEX checkitems_task ON checkitems (task_id, position);

ALTER TABLE timeentries RENAME COLUMN issue_id TO task_id;
DROP INDEX timeentries_issue;
CREATE INDEX timeentries_task ON timeentries (task_id, started_at);

UPDATE changes SET entity = 'task' WHERE entity = 'issue';
UPDATE changes SET field = 'task_id'
WHERE field = 'issue_id' AND entity IN ('checkitem', 'timeentry');
