-- When tasks and notes changed and who did it, so a review can say when he
-- works and what kept moving to another day. The change log keeps only the
-- newest write to each field, so nothing there says it. Rows are only ever
-- added; src/activity.rs is the one place that writes and reads them, and
-- devices never get them.
--
-- `agent` is null for the owner himself. `old` and `value` are JSON, kept
-- for the day a task is planned for (`do_on`) and its `status` alone.

CREATE TABLE task_activity (
    id      INTEGER PRIMARY KEY,
    task_id TEXT NOT NULL,
    at      INTEGER NOT NULL,
    field   TEXT NOT NULL,
    old     TEXT,
    value   TEXT,
    agent   TEXT
) STRICT;

CREATE INDEX task_activity_at ON task_activity (at);

-- When this server began keeping them, Unix ms: one row.
CREATE TABLE task_activity_since (at INTEGER NOT NULL) STRICT;
INSERT INTO task_activity_since (at) VALUES (CAST(unixepoch('subsec') * 1000 AS INTEGER));
