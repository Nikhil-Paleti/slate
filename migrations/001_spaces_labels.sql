-- Spaces split work from personal tasks. Labels belong to one space, or to
-- none (shared across spaces).
--
-- Every table is a view of the change log: rows are written by the sync
-- engine, never edited by hand. Ids are made by clients (UUIDv7 text) so
-- they can create things offline. There are no foreign keys, because
-- changes from different devices can arrive in any order; the engine checks
-- references instead. Deletes are soft (deleted = 1) so they sync too.
-- Times are Unix milliseconds.

CREATE TABLE spaces (
    id         TEXT PRIMARY KEY NOT NULL,
    name       TEXT NOT NULL DEFAULT '',
    key        TEXT NOT NULL DEFAULT '',  -- short prefix for issue ids, e.g. WRK
    position   TEXT NOT NULL DEFAULT '',  -- fractional sort key
    deleted    INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;

CREATE TABLE labels (
    id         TEXT PRIMARY KEY NOT NULL,
    space_id   TEXT,                       -- NULL: shared by all spaces
    name       TEXT NOT NULL DEFAULT '',
    color      TEXT NOT NULL DEFAULT '',  -- #rrggbb
    deleted    INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;

CREATE INDEX labels_space ON labels (space_id);
