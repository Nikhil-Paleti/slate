-- The spaces that split everything are gone; areas take over from them
-- (src/old_spaces.rs moves what they held).

-- What each one was: agents can be limited to one by its key, and
-- `slate purge-space` finds a deleted one by it. `space_id` is what it
-- became, or null for one that held everything.
CREATE TABLE retired_spaces (
    id       TEXT PRIMARY KEY NOT NULL,
    key      TEXT NOT NULL,
    name     TEXT NOT NULL,
    space_id TEXT
) STRICT;

-- A label that joined another one with its name.
CREATE TABLE label_aliases (
    old_id   TEXT PRIMARY KEY NOT NULL,
    label_id TEXT NOT NULL
) STRICT;
