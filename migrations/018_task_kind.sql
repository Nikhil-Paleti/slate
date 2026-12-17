-- A task's kind: task (work to do) or note (something to keep, like a
-- course, an article or an idea). Notes live in the same table so they're
-- made and edited the same way; every task view skips them, and they show
-- only on their project's and interest's pages. Every row so far is a task.

ALTER TABLE tasks ADD COLUMN kind TEXT NOT NULL DEFAULT 'task';

CREATE INDEX tasks_kind ON tasks (kind);
