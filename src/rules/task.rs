//! Tasks and notes: their interest, labels, kind and parent, and the
//! time entries on them.

use rusqlite::Transaction;
use serde_json::Value;

use super::Checked;
use crate::model::Reject;

/// Checks a change to `field` of the task `id`.
pub fn check(tx: &Transaction<'_>, id: &str, field: &str, value: &Value) -> Checked {
    // A task in a project belongs to its project's interest and can't name
    // its own (src/interests.rs).
    if field == "interest_id" && !value.is_null() {
        let in_project: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM tasks t JOIN projects p ON p.id = t.project_id
             WHERE t.id = ?1 AND p.deleted = 0)",
            [id],
            |r| r.get(0),
        )?;
        if in_project {
            return Ok(Err(Reject::new(
                "interest_follows_project",
                "a task in a project takes its project's interest; change the project's \
                 interest or move the task out of the project",
            )));
        }
    }

    if field == "labels" {
        for label in value
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if !super::exists(tx, "labels", label)? {
                return Ok(super::missing("label", label));
            }
        }
    }

    // A note stands on its own: it is never a subtask and never holds any.
    let note_subtask = |msg: &str| Ok(Err(Reject::new("note_subtask", msg)));
    if field == "kind" && value.as_str() == Some("note") {
        let (has_parent, has_children): (bool, bool) = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM tasks WHERE id = ?1 AND parent_id IS NOT NULL),
                    EXISTS (SELECT 1 FROM tasks WHERE parent_id = ?1 AND deleted = 0)",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if has_parent {
            return note_subtask("a subtask can't be a note; move it out of its parent first");
        }
        if has_children {
            return note_subtask("a task with subtasks can't be a note");
        }
        let timed: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM timeentries
             WHERE task_id = ?1 AND ended_at IS NULL AND deleted = 0)",
            [id],
            |r| r.get(0),
        )?;
        if timed {
            return Ok(Err(Reject::new(
                "note_timer",
                "this task's timer is running; stop it before making it a note",
            )));
        }
    }

    if field == "parent_id" {
        if let Some(parent) = value.as_str() {
            if is_note(tx, id)? {
                return note_subtask("a note can't be a subtask");
            }
            if is_note(tx, parent)? {
                return note_subtask("a note can't hold subtasks");
            }
            let depth = |msg: &str| Ok(Err(Reject::new("subtask_depth", msg)));
            if parent == id {
                return depth("a task can't be its own parent");
            }
            let grandparent: Option<String> =
                tx.query_row("SELECT parent_id FROM tasks WHERE id = ?1", [parent], |r| {
                    r.get(0)
                })?;
            if grandparent.is_some() {
                return depth("the parent is itself a subtask; subtasks go one level deep");
            }
            let has_children: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM tasks WHERE parent_id = ?1 AND deleted = 0)",
                [id],
                |r| r.get(0),
            )?;
            if has_children {
                return depth("this task has subtasks, so it can't become one");
            }
        }
    }
    Ok(Ok(()))
}

/// Whether the task `task` is a note.
fn is_note(tx: &Transaction<'_>, task: &str) -> rusqlite::Result<bool> {
    tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM tasks WHERE id = ?1 AND kind = 'note')",
        [task],
        |r| r.get(0),
    )
}

/// Checks a change to `field` of a time entry.
pub fn time_entry(tx: &Transaction<'_>, field: &str, value: &Value) -> Checked {
    // A note isn't work, so it takes no time.
    if field == "task_id" {
        if let Some(task) = value.as_str() {
            if is_note(tx, task)? {
                return Ok(Err(Reject::new("note_timer", "a note takes no timer")));
            }
        }
    }

    Ok(Ok(()))
}
