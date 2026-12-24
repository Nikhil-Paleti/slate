-- notes_position: a note's place on the Notes page, where all his notes from
-- every space and topic show in one list. A fractional key like `position`,
-- kept apart from it so the Notes page's order leaves the order in each topic
-- alone. Empty until he moves the note there; empty ones come first, newest
-- first.

ALTER TABLE tasks ADD COLUMN notes_position TEXT NOT NULL DEFAULT '';
