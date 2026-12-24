-- do_until: the last day he means to work on a task that takes several, from
-- its do_on day. Null for a task of one day. One that isn't after do_on, as an
-- older app can leave it, means nothing (src/plan.rs), so it's never refused
-- in sync.

ALTER TABLE tasks ADD COLUMN do_until TEXT;
