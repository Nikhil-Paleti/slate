-- Files he adds, for now pictures in descriptions. Only what they are: the
-- bytes are kept apart, under the same id (src/files/store.rs). Server
-- written, once the bytes are in place. unused_since is when the server
-- first saw that nothing shows the file; it isn't synced.

CREATE TABLE files (
    id           TEXT PRIMARY KEY NOT NULL,
    name         TEXT NOT NULL DEFAULT '',
    mime         TEXT NOT NULL DEFAULT '',
    size         INTEGER NOT NULL DEFAULT 0,
    width        INTEGER NOT NULL DEFAULT 0,
    height       INTEGER NOT NULL DEFAULT 0,
    unused_since INTEGER,
    deleted      INTEGER NOT NULL DEFAULT 0,
    created_at   INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL
) STRICT;

-- The largest picture slate takes, and how long one that nothing shows is
-- kept. Both empty until he sets them: no limit, and kept for good.
ALTER TABLE settings ADD COLUMN file_max_mb INTEGER;
ALTER TABLE settings ADD COLUMN remove_files_after_days INTEGER;
