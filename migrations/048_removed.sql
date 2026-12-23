-- What deleting a space changed on the work in it, so one step puts it all
-- back, on any device or by an agent: a JSON list of
-- [entity, id, field, value before, value after]. Null on a live space, and
-- on one deleted before this (src/space_moves.rs).

ALTER TABLE spaces ADD COLUMN removed TEXT;
