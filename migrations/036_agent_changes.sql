-- What agents changed on tasks and notes, so a task's history reads the
-- same on every device. The change log keeps only the newest write to each
-- field, so an agent's change left it as soon as anything else was written
-- there. A row here stays: `old` and `value` are JSON, and `settled` is
-- null while the change stands, 'undone' once the owner put the old value
-- back, or 'changed' once something else was written over it. Making a task
-- is one row, with the field 'made'.

CREATE TABLE agent_changes (
    id      INTEGER PRIMARY KEY,
    task_id TEXT NOT NULL,
    field   TEXT NOT NULL,
    old     TEXT,
    value   TEXT,
    agent   TEXT NOT NULL,
    hlc     TEXT NOT NULL,
    at      INTEGER NOT NULL,
    settled TEXT
) STRICT;

CREATE INDEX agent_changes_task ON agent_changes (task_id);

-- When this server began keeping them, Unix ms: one row. A device shows its
-- own record of agents' changes from before that.
CREATE TABLE agent_changes_since (at INTEGER NOT NULL) STRICT;
INSERT INTO agent_changes_since (at) VALUES (CAST(unixepoch('subsec') * 1000 AS INTEGER));
