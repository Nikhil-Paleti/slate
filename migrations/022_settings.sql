-- His settings for how slate plans a day: one row, id "me". Every one is
-- empty until he sets it, and the code has no default for any of them; a
-- feature that needs one asks him to set it instead.
--
-- evening_at: local HH:MM from when Today offers to move what's left to
--   tomorrow. Empty means Today never offers.

CREATE TABLE settings (
    id          TEXT PRIMARY KEY NOT NULL,
    evening_at  TEXT,
    deleted     INTEGER NOT NULL DEFAULT 0,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
) STRICT;
