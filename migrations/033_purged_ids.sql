-- purged_ids: rows a purge removed for good, by entity and id as in the
-- change log. A device that was offline during the purge may still hold
-- them; the server turns its changes to them away instead of making the
-- rows again.

CREATE TABLE purged_ids (
    entity TEXT NOT NULL,
    id     TEXT NOT NULL,
    PRIMARY KEY (entity, id)
) WITHOUT ROWID;
