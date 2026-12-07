-- How a habit looks: a color from mica's label hues (`blue`, `orange` ...)
-- and an icon name from mica's icon set (`book`, `dumbbell` ...). Both
-- start empty, which means "let the app choose": a color worked out from
-- the habit's id, so it stays put, and a plain dot for the icon. The
-- server checks the color against the hue list and the icon only for its
-- shape, so a new mica icon needs no migration.

ALTER TABLE habits ADD COLUMN color TEXT NOT NULL DEFAULT '';
ALTER TABLE habits ADD COLUMN icon  TEXT NOT NULL DEFAULT '';
