-- More than one area. A topic (`projects`), task or note keeps its first
-- area in its own interest_id, which gives it its color and gets its time;
-- each further area is a row here, joining that area to one topic or one
-- task. A row of its own means two devices that add different areas while
-- apart both keep theirs. An older app doesn't know these rows: it goes on
-- showing the first area alone, and pulls them once it's updated.

CREATE TABLE areaitems (
    id          TEXT PRIMARY KEY NOT NULL,
    interest_id TEXT,
    project_id  TEXT,
    task_id     TEXT,
    deleted     INTEGER NOT NULL DEFAULT 0,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
) STRICT;

CREATE INDEX areaitems_interest ON areaitems (interest_id);
CREATE INDEX areaitems_project  ON areaitems (project_id);
CREATE INDEX areaitems_task     ON areaitems (task_id);
