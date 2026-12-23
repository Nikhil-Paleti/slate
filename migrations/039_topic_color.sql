-- A topic's own color, from mica's label hues like an area's. Empty until he
-- picks one, and the topic takes its main area's color until then.

ALTER TABLE projects ADD COLUMN color TEXT NOT NULL DEFAULT '';
