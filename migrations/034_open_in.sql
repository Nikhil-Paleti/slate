-- open_in: how a task or note opens, "page" over the whole page or "side"
-- in the bar beside the list. Empty until he picks one, and the app opens
-- them as a full page until then.

ALTER TABLE settings ADD COLUMN open_in TEXT;
