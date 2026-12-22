-- The view a topic's page and an area's page open in, until he switches one:
-- topic_view is "list", "board" or "canvas", and area_view "tasks" or
-- "canvas". Empty until he picks, and the app opens the canvas until then.

ALTER TABLE settings ADD COLUMN topic_view TEXT;
ALTER TABLE settings ADD COLUMN area_view TEXT;
