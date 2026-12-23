-- A note is a task with no status. `kind` goes, and turning one into the
-- other is a change of status.
--
-- Each change made here takes the clock of the one it replaces, or the
-- oldest there is, so an edit made offline before the upgrade still wins.

-- A note that was ticked off (or canceled) is an archived one now.
UPDATE tasks SET archived_at = coalesce(closed_at, completed_at, updated_at)
WHERE kind = 'note' AND status IN ('done', 'canceled') AND archived_at IS NULL;
INSERT INTO changes (entity, entity_id, field, value, hlc, client_id, author)
SELECT 'task', id, 'archived_at', json_quote(archived_at), '0000000000000000-00000-server', 'server', 'server'
FROM tasks WHERE kind = 'note' AND status IN ('done', 'canceled')
ON CONFLICT (entity, entity_id, field) DO UPDATE SET value = excluded.value;

-- A device takes a task with no status in the log for a note, so one that
-- never had it written gets it here.
INSERT INTO changes (entity, entity_id, field, value, hlc, client_id, author)
SELECT 'task', id, 'status', json_quote(status), '0000000000000000-00000-server', 'server', 'server'
FROM tasks WHERE true
ON CONFLICT (entity, entity_id, field) DO NOTHING;

UPDATE changes SET value = 'null',
    hlc = coalesce(k.hlc, '0000000000000000-00000-server'),
    client_id = coalesce(k.client_id, 'server'),
    author = coalesce(k.author, 'server'),
    agent = k.agent
FROM tasks t LEFT JOIN changes k ON k.entity = 'task' AND k.entity_id = t.id AND k.field = 'kind'
WHERE changes.entity = 'task' AND changes.field = 'status' AND changes.entity_id = t.id
  AND t.kind = 'note';
UPDATE tasks SET status = NULL, closed_at = NULL, completed_at = NULL WHERE kind = 'note';
DELETE FROM changes WHERE entity = 'task' AND field = 'kind';

-- What agents turned stays in the task's history, as a change of status.
-- What it was before isn't known, so it can't be undone from there.
UPDATE agent_changes SET field = 'status',
    old = CASE WHEN value = '"note"' THEN '"todo"' ELSE 'null' END,
    value = CASE WHEN value = '"note"' THEN 'null' ELSE '"todo"' END,
    settled = coalesce(settled, 'changed')
WHERE field = 'kind';

-- An agent's change to a note's status is over too: undone, it would make
-- the note a task.
UPDATE agent_changes SET settled = 'changed'
WHERE field = 'status' AND settled IS NULL
  AND task_id IN (SELECT id FROM tasks WHERE kind = 'note');

DROP INDEX tasks_kind;
ALTER TABLE tasks DROP COLUMN kind;
