-- archive_after_days: archive done or canceled work once it has been closed
-- this many days. One setting for every space. Empty until he sets it, and
-- nothing is archived by itself until then.

ALTER TABLE settings ADD COLUMN archive_after_days INTEGER;
