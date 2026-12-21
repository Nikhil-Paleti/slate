-- Frames: titled, colored areas on a canvas that group cards by theme. A
-- card belongs to a frame by sitting inside its rect, so nothing else is
-- kept. A frame with a lane is tied to a task status: its cards stack in
-- the tasks' own order, and a card dropped in takes that status, which is
-- how a canvas can be laid out as a board.

CREATE TABLE frames (
    id         TEXT PRIMARY KEY NOT NULL,
    canvas_id  TEXT,
    name       TEXT NOT NULL DEFAULT '',
    color      TEXT NOT NULL DEFAULT '',
    rect       TEXT,
    lane       TEXT,
    deleted    INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;

CREATE INDEX frames_canvas ON frames (canvas_id);
