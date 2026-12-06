-- Checklists: an issue can hold a list of items to tick off, like a
-- shopping list. Each item is its own row, so ticking one on the phone and
-- adding another on the Mac both survive sync. Items keep their order in
-- `position`, the same kind of key issues use on the board.

CREATE TABLE checkitems (
    id         TEXT PRIMARY KEY NOT NULL,
    issue_id   TEXT,
    text       TEXT NOT NULL DEFAULT '',
    done       INTEGER NOT NULL DEFAULT 0,
    position   TEXT NOT NULL DEFAULT '',
    deleted    INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;

CREATE INDEX checkitems_issue ON checkitems (issue_id, position);
