-- Canvases: a project or an interest lays its tasks and notes out on a
-- plane. Each has one canvas, id "canvas_<its id>", so two devices that
-- open it offline make the same row.
--
-- A placement is where one task sits on one canvas. It's its own row, not
-- fields on the task, because a task can sit on its project's canvas and on
-- an interest's at once. rect is "x,y,w,h" in one field, so a drag on two
-- devices keeps one device's x and y together. A task with no placement on
-- a canvas waits off it, as unplaced.

CREATE TABLE canvases (
    id          TEXT PRIMARY KEY NOT NULL,
    project_id  TEXT,
    interest_id TEXT,
    deleted     INTEGER NOT NULL DEFAULT 0,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
) STRICT;

CREATE TABLE placements (
    id         TEXT PRIMARY KEY NOT NULL,
    canvas_id  TEXT,
    task_id    TEXT,
    rect       TEXT,
    deleted    INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;

CREATE INDEX placements_canvas ON placements (canvas_id);
CREATE INDEX placements_task ON placements (task_id);
