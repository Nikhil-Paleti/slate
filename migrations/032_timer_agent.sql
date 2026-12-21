-- Which agent started or logged each time entry: the token or OAuth app
-- named in the change that set its task_id (changes.agent). NULL when the
-- owner did it himself. The server keeps it from that change and never
-- syncs it; devices work it out from the same change's agent. Reports use
-- it to show the owner's own time apart from agents' time.
--
-- Entries made before now take the agent of the change that set their
-- task_id, which the change log still holds. Nothing else changes.

ALTER TABLE timeentries ADD COLUMN agent TEXT;

UPDATE timeentries SET agent = (
    SELECT c.agent FROM changes c
    WHERE c.entity = 'timeentry' AND c.entity_id = timeentries.id AND c.field = 'task_id'
);
