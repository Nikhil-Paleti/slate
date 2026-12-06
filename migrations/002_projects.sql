-- Projects group issues inside a space. Progress is computed from their
-- issues, not stored.

CREATE TABLE projects (
    id          TEXT PRIMARY KEY NOT NULL,
    space_id    TEXT,
    name        TEXT NOT NULL DEFAULT '',
    description TEXT NOT NULL DEFAULT '',   -- markdown
    status      TEXT NOT NULL DEFAULT 'planned'
                CHECK (status IN ('planned', 'active', 'paused', 'done', 'canceled')),
    position    TEXT NOT NULL DEFAULT '',
    deleted     INTEGER NOT NULL DEFAULT 0,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
) STRICT;

CREATE INDEX projects_space ON projects (space_id);
