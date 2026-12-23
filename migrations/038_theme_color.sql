-- The app's one theme color, the same on every device: the name of one of
-- mica's accents, like "blue" or "green". Empty until he picks one, and the
-- app is blue until then.

ALTER TABLE settings ADD COLUMN theme_color TEXT;
