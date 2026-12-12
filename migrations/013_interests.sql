-- Interests: the things he keeps coming back to (kernels, Rust,
-- pickleball). An interest has no space of its own; its projects, tasks
-- and habits keep theirs, so one interest (RL) can have work and personal
-- sides. Each project, task and habit belongs to at most one interest, and
-- a task in a project follows its project's interest.
--
-- state: active (being worked on now, at most 4 at once, checked by the
-- API rather than sync so an offline device is never turned away),
-- someday (parked) or archived. `why` is one line on why it matters.

CREATE TABLE interests (
    id          TEXT PRIMARY KEY NOT NULL,
    name        TEXT NOT NULL DEFAULT '',
    why         TEXT NOT NULL DEFAULT '',
    notes       TEXT NOT NULL DEFAULT '',   -- markdown
    state       TEXT NOT NULL DEFAULT 'someday'
                CHECK (state IN ('active', 'someday', 'archived')),
    color       TEXT NOT NULL DEFAULT '',
    icon        TEXT NOT NULL DEFAULT '',
    position    TEXT NOT NULL DEFAULT '',
    deleted     INTEGER NOT NULL DEFAULT 0,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
) STRICT;

ALTER TABLE projects ADD COLUMN interest_id TEXT;
ALTER TABLE tasks    ADD COLUMN interest_id TEXT;
ALTER TABLE habits   ADD COLUMN interest_id TEXT;

CREATE INDEX projects_interest ON projects (interest_id);
CREATE INDEX tasks_interest    ON tasks (interest_id);
CREATE INDEX habits_interest   ON habits (interest_id);
