-- The change log, source of truth for sync.
--
-- One row per field of every row in every table: the latest value that
-- won, with the hybrid logical clock (hlc) that decides who wins. Last
-- writer wins per field, so editing the title on a phone and the status on
-- a laptop, both offline, keeps both edits.
--
-- When a newer value wins, its row is replaced and gets a fresh seq. A
-- client pulls "everything with seq > my cursor", and seq 0 gives a full
-- snapshot. The log never grows past one row per field.
-- AUTOINCREMENT keeps seqs from ever being reused, so cursors stay valid.

CREATE TABLE changes (
    seq       INTEGER PRIMARY KEY AUTOINCREMENT,
    entity    TEXT NOT NULL,     -- space, label, project, issue
    entity_id TEXT NOT NULL,
    field     TEXT NOT NULL,
    value     TEXT NOT NULL CHECK (json_valid(value)),
    hlc       TEXT NOT NULL,
    client_id TEXT NOT NULL,     -- device that made the change
    UNIQUE (entity, entity_id, field)
) STRICT;
