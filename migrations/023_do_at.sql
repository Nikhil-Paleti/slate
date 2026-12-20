-- do_at: the time of day he means to work on a task, local 24-hour HH:MM,
-- on its do_on day. Its estimate is how long that takes, so a planned task
-- becomes a block of time. A time without a do_on day means nothing, and
-- clients ignore it; the server doesn't tie the two, so an offline edit to
-- one never turns away the other.

ALTER TABLE tasks ADD COLUMN do_at TEXT;
