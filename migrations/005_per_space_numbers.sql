-- Issue numbers count per space (WRK-1, WRK-2 and PER-1 can all exist), so
-- `number` is unique within a space rather than across the whole table.
-- SQLite can't drop a column constraint in place, so the table is rebuilt.
-- Existing numbers were globally unique, so they stay unique per space.
-- issue_counters remembers the last number handed out in each space, so a
-- number freed by moving an issue elsewhere is never given to another one.
-- It is server-side only and never synced.

CREATE TABLE issues_new (
    id           TEXT PRIMARY KEY NOT NULL,
    number       INTEGER,                     -- assigned by the server: WRK-12
    space_id     TEXT,
    project_id   TEXT,
    parent_id    TEXT,
    title        TEXT NOT NULL DEFAULT '',
    description  TEXT NOT NULL DEFAULT '',    -- markdown
    status       TEXT NOT NULL DEFAULT 'todo'
                 CHECK (status IN ('backlog', 'todo', 'in_progress', 'done', 'canceled')),
    priority     INTEGER NOT NULL DEFAULT 0   -- 0 none, 1 urgent, 2 high, 3 medium, 4 low
                 CHECK (priority BETWEEN 0 AND 4),
    labels       TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(labels)),
    due          TEXT,                        -- YYYY-MM-DD
    position     TEXT NOT NULL DEFAULT '',
    deleted      INTEGER NOT NULL DEFAULT 0,
    completed_at INTEGER,                     -- when status last became done
    created_at   INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL,
    UNIQUE (space_id, number)
) STRICT;

INSERT INTO issues_new SELECT
    id, number, space_id, project_id, parent_id, title, description, status,
    priority, labels, due, position, deleted, completed_at, created_at, updated_at
FROM issues;

DROP TABLE issues;
ALTER TABLE issues_new RENAME TO issues;

CREATE INDEX issues_space_status ON issues (space_id, status);
CREATE INDEX issues_project ON issues (project_id);
CREATE INDEX issues_parent ON issues (parent_id);

CREATE TABLE issue_counters (
    space_id TEXT PRIMARY KEY NOT NULL,
    last     INTEGER NOT NULL
) STRICT;

INSERT INTO issue_counters (space_id, last)
SELECT space_id, max(number) FROM issues
WHERE space_id IS NOT NULL AND number IS NOT NULL
GROUP BY space_id;
