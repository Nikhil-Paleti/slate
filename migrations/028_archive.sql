-- Archive: when a task (notes included) or a project was archived, or null
-- while it's live. Archived work drops out of everyday views but stays
-- editable, searchable and counted; it sits beside status, so a done task
-- stays done. Every row so far is live.

ALTER TABLE tasks    ADD COLUMN archived_at INTEGER;
ALTER TABLE projects ADD COLUMN archived_at INTEGER;
