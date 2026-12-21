-- Links between tasks (notes included): one blocks another, two relate, or
-- one is the source of another, like a paper's note and the task it led to.
-- A link is its own row, so it syncs like a checklist item, and it belongs
-- to its two tasks, not to any one view of them. A link whose task is
-- deleted stays, and lists leave it out.

CREATE TABLE links (
    id         TEXT PRIMARY KEY NOT NULL,
    from_id    TEXT,
    to_id      TEXT,
    kind       TEXT NOT NULL DEFAULT 'relates',
    deleted    INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;

CREATE INDEX links_from ON links (from_id);
CREATE INDEX links_to ON links (to_id);
