-- slate has no timers any more: an entry always has its end. Any that still
-- run stop here, at the upgrade. A device that stopped one offline has the
-- true end, so the end keeps the clock it has, or the oldest one there is,
-- and the device's own still wins when it arrives.

CREATE TEMP TABLE running AS
    SELECT id, max(started_at, CAST(unixepoch('subsec') * 1000 AS INTEGER)) AS ended_at
    FROM timeentries WHERE ended_at IS NULL AND started_at IS NOT NULL;

UPDATE changes SET value = (SELECT ended_at FROM running WHERE id = entity_id)
WHERE entity = 'timeentry' AND field = 'ended_at'
  AND entity_id IN (SELECT id FROM running);

INSERT INTO changes (entity, entity_id, field, value, hlc, client_id, author)
SELECT 'timeentry', id, 'ended_at', ended_at, '0000000000000000-00000-server', 'server', 'server'
FROM running WHERE true
ON CONFLICT (entity, entity_id, field) DO NOTHING;

UPDATE timeentries SET ended_at = (SELECT r.ended_at FROM running r WHERE r.id = timeentries.id)
WHERE id IN (SELECT id FROM running);

DROP TABLE running;
DROP INDEX timeentries_running;
