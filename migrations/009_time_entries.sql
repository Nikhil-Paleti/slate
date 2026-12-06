-- Time tracking: each stretch of work on an issue is one time entry. A
-- timer that's running is an entry with a start and no end yet; stopping it
-- sets `ended_at`. Entries added by hand after the fact have both. Times are
-- Unix milliseconds. Only one timer runs at a time: the server stops any
-- other running entry when a newer one starts (engine::settle_timers).

CREATE TABLE timeentries (
    id         TEXT PRIMARY KEY NOT NULL,
    issue_id   TEXT,
    started_at INTEGER,
    ended_at   INTEGER,                              -- null while running
    note       TEXT NOT NULL DEFAULT '',
    deleted    INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;

CREATE INDEX timeentries_issue ON timeentries (issue_id, started_at);
CREATE INDEX timeentries_running ON timeentries (started_at)
    WHERE ended_at IS NULL AND started_at IS NOT NULL AND deleted = 0;
