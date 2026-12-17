-- Notes moved into tasks of kind note in migration 19, so the old notes
-- table goes, and with it the change-log rows that wrote it. Devices skip
-- the entity anyway, and a device still on 0.2.0 that pushes an old note
-- is turned away and drops it.

DELETE FROM changes WHERE entity = 'note';
DROP TABLE notes;
