-- Full-text search over tasks (notes too) and projects: titles and names,
-- descriptions, checklist items and time-entry notes. It's derived and
-- server-only: never synced, and triggers keep it in step with every write,
-- so it can't drift from the rows. Search counts archived work too.
--
-- `search` is an FTS5 table, one row per task or project. Its rowid is
-- `search_ids.n`, so a row is found by kind and id without trusting the
-- tables' own rowids, which VACUUM may renumber.

CREATE TABLE search_ids (
    n    INTEGER PRIMARY KEY,
    kind TEXT NOT NULL,   -- task or project
    id   TEXT NOT NULL,
    UNIQUE (kind, id)
) STRICT;

CREATE VIRTUAL TABLE search USING fts5(
    title, body, checklist, notes,
    tokenize = 'unicode61 remove_diacritics 2',
    prefix = '2 3'
);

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

CREATE TRIGGER projects_search_insert AFTER INSERT ON projects BEGIN
    DELETE FROM search WHERE rowid = (SELECT n FROM search_ids WHERE kind = 'project' AND id = NEW.id);
    INSERT OR IGNORE INTO search_ids (kind, id) VALUES ('project', NEW.id);
    INSERT INTO search (rowid, title, body, checklist, notes)
    SELECT (SELECT n FROM search_ids WHERE kind = 'project' AND id = p.id),
           p.name, p.description, '', ''
    FROM projects p WHERE p.id = NEW.id AND p.deleted = 0;
END;

CREATE TRIGGER projects_search_update AFTER UPDATE OF name, description, deleted ON projects BEGIN
    DELETE FROM search WHERE rowid = (SELECT n FROM search_ids WHERE kind = 'project' AND id = NEW.id);
    INSERT OR IGNORE INTO search_ids (kind, id) VALUES ('project', NEW.id);
    INSERT INTO search (rowid, title, body, checklist, notes)
    SELECT (SELECT n FROM search_ids WHERE kind = 'project' AND id = p.id),
           p.name, p.description, '', ''
    FROM projects p WHERE p.id = NEW.id AND p.deleted = 0;
END;

CREATE TRIGGER projects_search_delete AFTER DELETE ON projects BEGIN
    DELETE FROM search WHERE rowid = (SELECT n FROM search_ids WHERE kind = 'project' AND id = OLD.id);
    DELETE FROM search_ids WHERE kind = 'project' AND id = OLD.id;
END;

-- Everything there is now.
INSERT INTO search_ids (kind, id)
SELECT 'task', id FROM tasks WHERE deleted = 0
UNION ALL
SELECT 'project', id FROM projects WHERE deleted = 0;

INSERT INTO search (rowid, title, body, checklist, notes)
SELECT s.n, t.title, t.description,
       coalesce((SELECT group_concat(k.text, char(10)) FROM checkitems k
                 WHERE k.task_id = t.id AND k.deleted = 0), ''),
       coalesce((SELECT group_concat(e.note, char(10)) FROM timeentries e
                 WHERE e.task_id = t.id AND e.deleted = 0 AND e.note != ''), '')
FROM search_ids s JOIN tasks t ON t.id = s.id
WHERE s.kind = 'task';

INSERT INTO search (rowid, title, body, checklist, notes)
SELECT s.n, p.name, p.description, '', ''
FROM search_ids s JOIN projects p ON p.id = s.id
WHERE s.kind = 'project';
