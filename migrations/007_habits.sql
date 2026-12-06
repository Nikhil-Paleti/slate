-- Habits: things to do on a schedule, ticked off once a day. A habit lives
-- in a space like a project does. Its schedule is JSON, one of
--   {"every": "day"}          every day
--   {"days": [1, 3, 5]}       set weekdays, Monday = 1 ... Sunday = 7
--   {"per_week": 3}           any 3 days in a Monday-to-Sunday week
-- and `target` is how many times a day counts as done (1 for a plain tick).

CREATE TABLE habits (
    id         TEXT PRIMARY KEY NOT NULL,
    space_id   TEXT,
    name       TEXT NOT NULL DEFAULT '',
    notes      TEXT NOT NULL DEFAULT '',             -- markdown
    schedule   TEXT NOT NULL DEFAULT '{"every":"day"}' CHECK (json_valid(schedule)),
    target     INTEGER NOT NULL DEFAULT 1 CHECK (target BETWEEN 1 AND 99),
    starts     TEXT,                                 -- YYYY-MM-DD: first day that counts
    archived   INTEGER NOT NULL DEFAULT 0,           -- paused: kept, but off Today
    position   TEXT NOT NULL DEFAULT '',
    deleted    INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;

CREATE INDEX habits_space ON habits (space_id);

-- One row per habit per day. Its id is "<habit id>_<yyyymmdd>", so two
-- devices ticking the same habit on the same day write the same row and
-- sync settles it like any other field. Undo sets count back to 0; rows are
-- never removed. `date` is the day on the device that ticked it.

CREATE TABLE checkins (
    id         TEXT PRIMARY KEY NOT NULL,
    habit_id   TEXT,
    date       TEXT,                                 -- YYYY-MM-DD
    count      INTEGER NOT NULL DEFAULT 0 CHECK (count BETWEEN 0 AND 999),
    skipped    INTEGER NOT NULL DEFAULT 0,           -- a day off; doesn't break a streak
    deleted    INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;

CREATE INDEX checkins_habit_date ON checkins (habit_id, date);
