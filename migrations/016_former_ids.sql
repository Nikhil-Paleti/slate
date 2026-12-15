-- Old short ids. When a task moves to another space it gets the next
-- number there (WRK-3 becomes PER-20), and its old id is kept here so
-- links, the CLI and agents that still say WRK-3 find it.
--
-- Kept on the server only: devices ask the server for an id they don't
-- know. Space ids, not keys, so renaming a space's key keeps them right.

CREATE TABLE task_former_ids (
    space_id TEXT    NOT NULL,
    number   INTEGER NOT NULL,
    task_id  TEXT    NOT NULL,
    PRIMARY KEY (space_id, number)
) WITHOUT ROWID;
