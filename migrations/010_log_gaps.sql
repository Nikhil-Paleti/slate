-- Restores from a backup. Each time the server starts, the change log's
-- seq jumps ahead to the clock (Unix ms), and the jump is kept here: seqs
-- strictly between `after` and `upto` were never handed out. A restored
-- copy of the database hands out its old seqs again, so a device whose
-- cursor falls in a jump, or past the log's end, has numbers this copy
-- never gave it, and pull tells it to start over (sync::pull).

CREATE TABLE log_gaps (
    after INTEGER NOT NULL,
    upto  INTEGER NOT NULL
) STRICT;
