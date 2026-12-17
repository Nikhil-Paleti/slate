-- Notes: things to keep on a project or an interest that aren't work to do
-- yet, like a course, an article or an idea. A note is a line of text with
-- an optional link, and can be ticked off. Pinned notes show at the top of
-- their project's or interest's page; a pinned note with a link is how a
-- project keeps its links.
--
-- A note belongs to exactly one project or one interest, set when it's made
-- and never changed (the engine turns away a second or different parent),
-- so two devices can't leave it under both. Notes never count as tasks: no
-- list, board, budget or week sees them.

CREATE TABLE notes (
    id          TEXT PRIMARY KEY NOT NULL,
    project_id  TEXT,
    interest_id TEXT,
    text        TEXT NOT NULL DEFAULT '',
    url         TEXT NOT NULL DEFAULT '',   -- '' or an http(s) link
    done        INTEGER NOT NULL DEFAULT 0,
    pinned      INTEGER NOT NULL DEFAULT 0,
    position    TEXT NOT NULL DEFAULT '',
    deleted     INTEGER NOT NULL DEFAULT 0,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
) STRICT;

CREATE INDEX notes_project  ON notes (project_id, position);
CREATE INDEX notes_interest ON notes (interest_id, position);
