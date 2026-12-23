-- Tasks have random ids. `short_id` is 8 characters, the same length for
-- every task, made by the device that makes the task; a number no longer
-- counts up in each space. The ids from before (PER-12) stay: `old_id` is
-- the task's last one, and `old_ids` has every one it ever had, so links,
-- the command and agents that say PER-12 still find it.
--
-- src/moves.rs runs this file in two parts: up to the line below, then
-- after it has made each task's short id.

ALTER TABLE tasks ADD COLUMN short_id TEXT;
ALTER TABLE tasks ADD COLUMN old_id TEXT;
CREATE UNIQUE INDEX tasks_short_id ON tasks (short_id);
-- Finds the ones to fill in, at the end of each push, without a scan.
CREATE INDEX tasks_no_short_id ON tasks (id) WHERE short_id IS NULL;

CREATE TABLE old_ids (
    old_id  TEXT PRIMARY KEY NOT NULL,
    task_id TEXT NOT NULL
) STRICT, WITHOUT ROWID;
CREATE INDEX old_ids_task ON old_ids (task_id);

-- A deleted space's key can have been taken by a new one, so the live
-- space's ids go in first, and what a task had before it moved after them.
INSERT OR IGNORE INTO old_ids (old_id, task_id)
SELECT upper(s.key) || '-' || t.number, t.id
FROM tasks t JOIN spaces s ON s.id = t.space_id
WHERE t.number IS NOT NULL AND s.key <> '' AND s.deleted = 0;
INSERT OR IGNORE INTO old_ids (old_id, task_id)
SELECT upper(s.key) || '-' || f.number, f.task_id
FROM task_former_ids f JOIN spaces s ON s.id = f.space_id
WHERE s.key <> '' AND s.deleted = 0;
INSERT OR IGNORE INTO old_ids (old_id, task_id)
SELECT upper(s.key) || '-' || t.number, t.id
FROM tasks t JOIN spaces s ON s.id = t.space_id
WHERE t.number IS NOT NULL AND s.key <> '' AND s.deleted <> 0;

UPDATE tasks SET old_id = (
    SELECT o.old_id FROM old_ids o JOIN spaces s ON s.id = tasks.space_id
    WHERE o.task_id = tasks.id AND o.old_id = upper(s.key) || '-' || tasks.number
);

-- short ids --

-- Devices pull both. Nothing has written either before, so they get the
-- oldest clock there is.
INSERT INTO changes (entity, entity_id, field, value, hlc, client_id, author)
SELECT 'task', id, 'short_id', json_quote(short_id), '0000000000000000-00000-server', 'server', 'server'
FROM tasks WHERE short_id IS NOT NULL;
INSERT INTO changes (entity, entity_id, field, value, hlc, client_id, author)
SELECT 'task', id, 'old_id', json_quote(old_id), '0000000000000000-00000-server', 'server', 'server'
FROM tasks WHERE old_id IS NOT NULL;
