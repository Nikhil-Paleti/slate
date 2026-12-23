-- The tables take the names the app uses: what were areas (interests) are
-- spaces, and what were projects are topics. The first spaces are gone, and
-- with them each row's old space_id, the task numbers that counted up in
-- them, weekly hours, budgets and a habit's minutes. `old_ids` and
-- `retired_spaces` (042, 043) already hold what's still looked up by.
--
-- Every change keeps its clock, so an edit made offline before the upgrade
-- still wins or loses as it would have.

-- The triggers that keep `search` in step name the tables; they're made
-- again at the end. The index itself stays as it is.
DROP TRIGGER tasks_search_insert;
DROP TRIGGER tasks_search_update;
DROP TRIGGER tasks_search_delete;
DROP TRIGGER checkitems_search_insert;
DROP TRIGGER checkitems_search_update;
DROP TRIGGER checkitems_search_delete;
DROP TRIGGER timeentries_search_insert;
DROP TRIGGER timeentries_search_update;
DROP TRIGGER timeentries_search_delete;
DROP TRIGGER projects_search_insert;
DROP TRIGGER projects_search_update;
DROP TRIGGER projects_search_delete;

-- The change log --

-- The old meaning of space goes first, or the two would mix.
DELETE FROM changes WHERE entity = 'space'
    OR (field = 'space_id' AND entity IN ('task', 'project', 'label', 'habit'))
    OR (entity = 'task' AND field = 'number')
    OR (entity = 'interest' AND field = 'budget')
    OR (entity = 'habit' AND field = 'minutes');
UPDATE changes SET field = 'space_id'
WHERE field = 'interest_id' AND entity IN ('task', 'project', 'habit', 'areaitem', 'canvas');
UPDATE changes SET field = 'topic_id'
WHERE field = 'project_id' AND entity IN ('task', 'areaitem', 'canvas');
UPDATE changes SET field = 'space_view' WHERE entity = 'setting' AND field = 'area_view';
UPDATE changes SET entity = 'space' WHERE entity = 'interest';
UPDATE changes SET entity = 'topic' WHERE entity = 'project';
UPDATE changes SET entity = 'spaceitem' WHERE entity = 'areaitem';

DELETE FROM agent_changes WHERE field IN ('space_id', 'number');
UPDATE agent_changes SET field = 'space_id' WHERE field = 'interest_id';
UPDATE agent_changes SET field = 'topic_id' WHERE field = 'project_id';

DELETE FROM purged_ids WHERE entity = 'space';
UPDATE purged_ids SET entity = 'space' WHERE entity = 'interest';
UPDATE purged_ids SET entity = 'topic' WHERE entity = 'project';
UPDATE purged_ids SET entity = 'spaceitem' WHERE entity = 'areaitem';

UPDATE search_ids SET kind = 'topic' WHERE kind = 'project';

-- The tables --

DROP TABLE spaces;
ALTER TABLE interests RENAME TO spaces;
ALTER TABLE spaces DROP COLUMN budget;

DROP INDEX projects_space;
DROP INDEX projects_interest;
ALTER TABLE projects RENAME TO topics;
ALTER TABLE topics DROP COLUMN space_id;
ALTER TABLE topics RENAME COLUMN interest_id TO space_id;
CREATE INDEX topics_space ON topics (space_id);

DROP INDEX labels_space;
ALTER TABLE labels DROP COLUMN space_id;

DROP INDEX habits_space;
DROP INDEX habits_interest;
ALTER TABLE habits DROP COLUMN space_id;
ALTER TABLE habits DROP COLUMN minutes;
ALTER TABLE habits RENAME COLUMN interest_id TO space_id;
CREATE INDEX habits_space ON habits (space_id);

DROP INDEX areaitems_interest;
DROP INDEX areaitems_project;
DROP INDEX areaitems_task;
ALTER TABLE areaitems RENAME TO spaceitems;
ALTER TABLE spaceitems RENAME COLUMN interest_id TO space_id;
ALTER TABLE spaceitems RENAME COLUMN project_id TO topic_id;
CREATE INDEX spaceitems_space ON spaceitems (space_id);
CREATE INDEX spaceitems_topic ON spaceitems (topic_id);
CREATE INDEX spaceitems_task ON spaceitems (task_id);

ALTER TABLE canvases RENAME COLUMN interest_id TO space_id;
ALTER TABLE canvases RENAME COLUMN project_id TO topic_id;

ALTER TABLE settings RENAME COLUMN area_view TO space_view;

-- A number was unique in its space, and SQLite can't drop a constraint in
-- place, so this one is built again. A status can be null now: a note has
-- none (045).
CREATE TABLE tasks_new (
    id           TEXT PRIMARY KEY NOT NULL,
    short_id     TEXT,
    old_id       TEXT,                        -- PER-12, from before short ids
    space_id     TEXT,
    topic_id     TEXT,
    parent_id    TEXT,
    title        TEXT NOT NULL DEFAULT '',
    description  TEXT NOT NULL DEFAULT '',    -- markdown
    status       TEXT DEFAULT 'todo'
                 CHECK (status IN ('backlog', 'todo', 'in_progress', 'done', 'canceled')),
    priority     INTEGER NOT NULL DEFAULT 0   -- 0 none, 1 urgent, 2 high, 3 medium, 4 low
                 CHECK (priority BETWEEN 0 AND 4),
    labels       TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(labels)),
    estimate     INTEGER,                     -- minutes
    do_on        TEXT,                        -- YYYY-MM-DD
    do_at        TEXT,                        -- HH:MM
    due          TEXT,                        -- YYYY-MM-DD
    kind         TEXT NOT NULL DEFAULT 'task',
    position     TEXT NOT NULL DEFAULT '',
    completed_at INTEGER,                     -- when status last became done
    closed_at    INTEGER,                     -- done or canceled
    archived_at  INTEGER,
    deleted      INTEGER NOT NULL DEFAULT 0,
    created_at   INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL
) STRICT;

INSERT INTO tasks_new (id, short_id, old_id, space_id, topic_id, parent_id,
    title, description, status, priority, labels, estimate, do_on, do_at, due,
    kind, position, completed_at, closed_at, archived_at, deleted, created_at,
    updated_at)
SELECT id, short_id, old_id, interest_id, project_id, parent_id,
    title, description, status, priority, labels, estimate, do_on, do_at, due,
    kind, position, completed_at, closed_at, archived_at, deleted, created_at,
    updated_at
FROM tasks;

DROP TABLE tasks;
ALTER TABLE tasks_new RENAME TO tasks;

CREATE UNIQUE INDEX tasks_short_id ON tasks (short_id);
CREATE INDEX tasks_no_short_id ON tasks (id) WHERE short_id IS NULL;
CREATE INDEX tasks_space ON tasks (space_id);
CREATE INDEX tasks_topic ON tasks (topic_id);
CREATE INDEX tasks_parent ON tasks (parent_id);
CREATE INDEX tasks_status ON tasks (status);
CREATE INDEX tasks_kind ON tasks (kind);
CREATE INDEX tasks_do_on ON tasks (do_on);
CREATE INDEX tasks_closed ON tasks (closed_at) WHERE closed_at IS NOT NULL;

DROP TABLE task_counters;
DROP TABLE task_former_ids;

-- Search (031), by the new names --

CREATE TRIGGER tasks_search_insert AFTER INSERT ON tasks BEGIN
    DELETE FROM search WHERE rowid = (SELECT n FROM search_ids WHERE kind = 'task' AND id = NEW.id);
    INSERT OR IGNORE INTO search_ids (kind, id) VALUES ('task', NEW.id);
    INSERT INTO search (rowid, title, body, checklist, notes)
    SELECT (SELECT n FROM search_ids WHERE kind = 'task' AND id = t.id),
           t.title, t.description,
           coalesce((SELECT group_concat(k.text, char(10)) FROM checkitems k
                     WHERE k.task_id = t.id AND k.deleted = 0), ''),
           coalesce((SELECT group_concat(e.note, char(10)) FROM timeentries e
                     WHERE e.task_id = t.id AND e.deleted = 0 AND e.note != ''), '')
    FROM tasks t WHERE t.id = NEW.id AND t.deleted = 0;
END;

CREATE TRIGGER tasks_search_update AFTER UPDATE OF title, description, deleted ON tasks BEGIN
    DELETE FROM search WHERE rowid = (SELECT n FROM search_ids WHERE kind = 'task' AND id = NEW.id);
    INSERT OR IGNORE INTO search_ids (kind, id) VALUES ('task', NEW.id);
    INSERT INTO search (rowid, title, body, checklist, notes)
    SELECT (SELECT n FROM search_ids WHERE kind = 'task' AND id = t.id),
           t.title, t.description,
           coalesce((SELECT group_concat(k.text, char(10)) FROM checkitems k
                     WHERE k.task_id = t.id AND k.deleted = 0), ''),
           coalesce((SELECT group_concat(e.note, char(10)) FROM timeentries e
                     WHERE e.task_id = t.id AND e.deleted = 0 AND e.note != ''), '')
    FROM tasks t WHERE t.id = NEW.id AND t.deleted = 0;
END;

CREATE TRIGGER tasks_search_delete AFTER DELETE ON tasks BEGIN
    DELETE FROM search WHERE rowid = (SELECT n FROM search_ids WHERE kind = 'task' AND id = OLD.id);
    DELETE FROM search_ids WHERE kind = 'task' AND id = OLD.id;
END;

CREATE TRIGGER checkitems_search_insert AFTER INSERT ON checkitems BEGIN
    DELETE FROM search WHERE rowid = (SELECT n FROM search_ids WHERE kind = 'task' AND id = NEW.task_id);
    INSERT OR IGNORE INTO search_ids (kind, id) VALUES ('task', NEW.task_id);
    INSERT INTO search (rowid, title, body, checklist, notes)
    SELECT (SELECT n FROM search_ids WHERE kind = 'task' AND id = t.id),
           t.title, t.description,
           coalesce((SELECT group_concat(k.text, char(10)) FROM checkitems k
                     WHERE k.task_id = t.id AND k.deleted = 0), ''),
           coalesce((SELECT group_concat(e.note, char(10)) FROM timeentries e
                     WHERE e.task_id = t.id AND e.deleted = 0 AND e.note != ''), '')
    FROM tasks t WHERE t.id = NEW.task_id AND t.deleted = 0;
END;

CREATE TRIGGER checkitems_search_update AFTER UPDATE OF text, deleted, task_id ON checkitems BEGIN
    DELETE FROM search WHERE rowid = (SELECT n FROM search_ids WHERE kind = 'task' AND id = NEW.task_id);
    INSERT OR IGNORE INTO search_ids (kind, id) VALUES ('task', NEW.task_id);
    INSERT INTO search (rowid, title, body, checklist, notes)
    SELECT (SELECT n FROM search_ids WHERE kind = 'task' AND id = t.id),
           t.title, t.description,
           coalesce((SELECT group_concat(k.text, char(10)) FROM checkitems k
                     WHERE k.task_id = t.id AND k.deleted = 0), ''),
           coalesce((SELECT group_concat(e.note, char(10)) FROM timeentries e
                     WHERE e.task_id = t.id AND e.deleted = 0 AND e.note != ''), '')
    FROM tasks t WHERE t.id = NEW.task_id AND t.deleted = 0;
    DELETE FROM search WHERE rowid = (SELECT n FROM search_ids WHERE kind = 'task' AND id = OLD.task_id);
    INSERT OR IGNORE INTO search_ids (kind, id) VALUES ('task', OLD.task_id);
    INSERT INTO search (rowid, title, body, checklist, notes)
    SELECT (SELECT n FROM search_ids WHERE kind = 'task' AND id = t.id),
           t.title, t.description,
           coalesce((SELECT group_concat(k.text, char(10)) FROM checkitems k
                     WHERE k.task_id = t.id AND k.deleted = 0), ''),
           coalesce((SELECT group_concat(e.note, char(10)) FROM timeentries e
                     WHERE e.task_id = t.id AND e.deleted = 0 AND e.note != ''), '')
    FROM tasks t WHERE t.id = OLD.task_id AND t.deleted = 0;
END;

CREATE TRIGGER checkitems_search_delete AFTER DELETE ON checkitems BEGIN
    DELETE FROM search WHERE rowid = (SELECT n FROM search_ids WHERE kind = 'task' AND id = OLD.task_id);
    INSERT OR IGNORE INTO search_ids (kind, id) VALUES ('task', OLD.task_id);
    INSERT INTO search (rowid, title, body, checklist, notes)
    SELECT (SELECT n FROM search_ids WHERE kind = 'task' AND id = t.id),
           t.title, t.description,
           coalesce((SELECT group_concat(k.text, char(10)) FROM checkitems k
                     WHERE k.task_id = t.id AND k.deleted = 0), ''),
           coalesce((SELECT group_concat(e.note, char(10)) FROM timeentries e
                     WHERE e.task_id = t.id AND e.deleted = 0 AND e.note != ''), '')
    FROM tasks t WHERE t.id = OLD.task_id AND t.deleted = 0;
END;

CREATE TRIGGER timeentries_search_insert AFTER INSERT ON timeentries BEGIN
    DELETE FROM search WHERE rowid = (SELECT n FROM search_ids WHERE kind = 'task' AND id = NEW.task_id);
    INSERT OR IGNORE INTO search_ids (kind, id) VALUES ('task', NEW.task_id);
    INSERT INTO search (rowid, title, body, checklist, notes)
    SELECT (SELECT n FROM search_ids WHERE kind = 'task' AND id = t.id),
           t.title, t.description,
           coalesce((SELECT group_concat(k.text, char(10)) FROM checkitems k
                     WHERE k.task_id = t.id AND k.deleted = 0), ''),
           coalesce((SELECT group_concat(e.note, char(10)) FROM timeentries e
                     WHERE e.task_id = t.id AND e.deleted = 0 AND e.note != ''), '')
    FROM tasks t WHERE t.id = NEW.task_id AND t.deleted = 0;
END;

CREATE TRIGGER timeentries_search_update AFTER UPDATE OF note, deleted, task_id ON timeentries BEGIN
    DELETE FROM search WHERE rowid = (SELECT n FROM search_ids WHERE kind = 'task' AND id = NEW.task_id);
    INSERT OR IGNORE INTO search_ids (kind, id) VALUES ('task', NEW.task_id);
    INSERT INTO search (rowid, title, body, checklist, notes)
    SELECT (SELECT n FROM search_ids WHERE kind = 'task' AND id = t.id),
           t.title, t.description,
           coalesce((SELECT group_concat(k.text, char(10)) FROM checkitems k
                     WHERE k.task_id = t.id AND k.deleted = 0), ''),
           coalesce((SELECT group_concat(e.note, char(10)) FROM timeentries e
                     WHERE e.task_id = t.id AND e.deleted = 0 AND e.note != ''), '')
    FROM tasks t WHERE t.id = NEW.task_id AND t.deleted = 0;
    DELETE FROM search WHERE rowid = (SELECT n FROM search_ids WHERE kind = 'task' AND id = OLD.task_id);
    INSERT OR IGNORE INTO search_ids (kind, id) VALUES ('task', OLD.task_id);
    INSERT INTO search (rowid, title, body, checklist, notes)
    SELECT (SELECT n FROM search_ids WHERE kind = 'task' AND id = t.id),
           t.title, t.description,
           coalesce((SELECT group_concat(k.text, char(10)) FROM checkitems k
                     WHERE k.task_id = t.id AND k.deleted = 0), ''),
           coalesce((SELECT group_concat(e.note, char(10)) FROM timeentries e
                     WHERE e.task_id = t.id AND e.deleted = 0 AND e.note != ''), '')
    FROM tasks t WHERE t.id = OLD.task_id AND t.deleted = 0;
END;

CREATE TRIGGER timeentries_search_delete AFTER DELETE ON timeentries BEGIN
    DELETE FROM search WHERE rowid = (SELECT n FROM search_ids WHERE kind = 'task' AND id = OLD.task_id);
    INSERT OR IGNORE INTO search_ids (kind, id) VALUES ('task', OLD.task_id);
    INSERT INTO search (rowid, title, body, checklist, notes)
    SELECT (SELECT n FROM search_ids WHERE kind = 'task' AND id = t.id),
           t.title, t.description,
           coalesce((SELECT group_concat(k.text, char(10)) FROM checkitems k
                     WHERE k.task_id = t.id AND k.deleted = 0), ''),
           coalesce((SELECT group_concat(e.note, char(10)) FROM timeentries e
                     WHERE e.task_id = t.id AND e.deleted = 0 AND e.note != ''), '')
    FROM tasks t WHERE t.id = OLD.task_id AND t.deleted = 0;
END;

CREATE TRIGGER topics_search_insert AFTER INSERT ON topics BEGIN
    DELETE FROM search WHERE rowid = (SELECT n FROM search_ids WHERE kind = 'topic' AND id = NEW.id);
    INSERT OR IGNORE INTO search_ids (kind, id) VALUES ('topic', NEW.id);
    INSERT INTO search (rowid, title, body, checklist, notes)
    SELECT (SELECT n FROM search_ids WHERE kind = 'topic' AND id = p.id),
           p.name, p.description, '', ''
    FROM topics p WHERE p.id = NEW.id AND p.deleted = 0;
END;

CREATE TRIGGER topics_search_update AFTER UPDATE OF name, description, deleted ON topics BEGIN
    DELETE FROM search WHERE rowid = (SELECT n FROM search_ids WHERE kind = 'topic' AND id = NEW.id);
    INSERT OR IGNORE INTO search_ids (kind, id) VALUES ('topic', NEW.id);
    INSERT INTO search (rowid, title, body, checklist, notes)
    SELECT (SELECT n FROM search_ids WHERE kind = 'topic' AND id = p.id),
           p.name, p.description, '', ''
    FROM topics p WHERE p.id = NEW.id AND p.deleted = 0;
END;

CREATE TRIGGER topics_search_delete AFTER DELETE ON topics BEGIN
    DELETE FROM search WHERE rowid = (SELECT n FROM search_ids WHERE kind = 'topic' AND id = OLD.id);
    DELETE FROM search_ids WHERE kind = 'topic' AND id = OLD.id;
END;
