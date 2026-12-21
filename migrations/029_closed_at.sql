-- When a task (notes too) or a project was closed: its status became done
-- or canceled. Null while open. The server keeps it from status changes and
-- never syncs it; devices work it out from the status change's clock, like
-- completed_at. Auto-archive counts from it and reviews group by it.
--
-- Work closed before now takes its completed_at, or else the clock of the
-- change that set its status.

ALTER TABLE tasks    ADD COLUMN closed_at INTEGER;
ALTER TABLE projects ADD COLUMN closed_at INTEGER;

UPDATE tasks SET closed_at = coalesce(
    CASE WHEN status = 'done' THEN completed_at END,
    (SELECT CAST(substr(c.hlc, 1, 16) AS INTEGER) FROM changes c
     WHERE c.entity = 'task' AND c.entity_id = tasks.id AND c.field = 'status'),
    updated_at)
WHERE status IN ('done', 'canceled');

UPDATE projects SET closed_at = coalesce(
    (SELECT CAST(substr(c.hlc, 1, 16) AS INTEGER) FROM changes c
     WHERE c.entity = 'project' AND c.entity_id = projects.id AND c.field = 'status'),
    updated_at)
WHERE status IN ('done', 'canceled');

CREATE INDEX tasks_closed ON tasks (closed_at) WHERE closed_at IS NOT NULL;
