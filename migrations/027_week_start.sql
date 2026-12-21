-- week_start: the day his weeks start on, 0 Sunday, 1 Monday, up to 6
-- Saturday, as mica numbers them. Empty until he sets it; the calendar and
-- the day strips start on Monday until then.

ALTER TABLE settings ADD COLUMN week_start INTEGER;
