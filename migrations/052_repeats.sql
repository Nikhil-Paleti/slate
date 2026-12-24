-- A task that comes back. `repeats` is how, as JSON: every week on set
-- weekdays, every month on a day, or every year on a date
-- (core/src/repeat.rs). `repeat_day` is the date this turn of it stands for,
-- wherever its day was moved, and `missed_on` the turn it took the place of.

ALTER TABLE tasks ADD COLUMN repeats TEXT;
ALTER TABLE tasks ADD COLUMN repeat_day TEXT;
ALTER TABLE tasks ADD COLUMN missed_on TEXT;
