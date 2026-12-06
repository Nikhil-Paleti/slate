-- Issues. Sub-issues go one level deep: an issue with a parent can't have
-- children (the engine enforces it). Labels are a JSON array of label ids,
-- which keeps sync to one field per issue.

CREATE TABLE issues (
    id           TEXT PRIMARY KEY NOT NULL,
    number       INTEGER UNIQUE,              -- assigned by the server: WRK-12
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
    updated_at   INTEGER NOT NULL
) STRICT;

CREATE INDEX issues_space_status ON issues (space_id, status);
CREATE INDEX issues_project ON issues (project_id);
CREATE INDEX issues_parent ON issues (parent_id);
