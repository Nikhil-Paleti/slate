-- Time budgets. All of them are his settings: empty until he sets them,
-- and the code has no default for any of them.
--
-- spaces.weekly_min: hours he has for the space in a week, in minutes.
-- spaces.day_min: how long a working day is in the space, so "2d" in an
--   estimate means something; until it's set, estimates take hours only.
-- habits.minutes: how long one session takes.
-- interests.budget: minutes a week for the interest, per space, as JSON
--   like {"<space id>": 240}, since an interest can have a side in each.

ALTER TABLE spaces    ADD COLUMN weekly_min INTEGER;
ALTER TABLE spaces    ADD COLUMN day_min    INTEGER;
ALTER TABLE habits    ADD COLUMN minutes    INTEGER;
ALTER TABLE interests ADD COLUMN budget     TEXT;
