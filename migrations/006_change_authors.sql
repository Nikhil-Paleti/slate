-- Who made each change, as tessera named them: `author` is the person,
-- `agent` the token or OAuth app they acted through (NULL when they signed
-- in themselves). Changes logged before this have an empty author.

ALTER TABLE changes ADD COLUMN author TEXT NOT NULL DEFAULT '';
ALTER TABLE changes ADD COLUMN agent TEXT;
