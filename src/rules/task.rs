//! Tasks and notes: their space, labels, status and parent, and the
//! time entries on them.

use rusqlite::Transaction;
use serde_json::Value;

use super::Checked;
use crate::model::Reject;

/// Checks a change to `field` of the task `id`.
pub fn check(tx: &Transaction<'_>, id: &str, field: &str, value: &Value) -> Checked {
    // A task in a topic belongs to its topic's space and can't name
    // its own (src/space_items.rs).
    if field == "space_id" && !value.is_null() {
        let in_topic: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM tasks t JOIN topics p ON p.id = t.topic_id
             WHERE t.id = ?1 AND p.deleted = 0)",
            [id],
            |r| r.get(0),
        )?;
        if in_topic {
            return Ok(Err(Reject::new(
                "space_follows_topic",
                "a task in a topic takes its main space from the topic; send spaces to put it \
                 in more, or change the topic's spaces",
            )));
        }
    }

    // A short id is set once, or links to it would open nothing.
    if field == "short_id"
        && crate::ids::of(tx, id)?.is_some_and(|now| Some(now.as_str()) != value.as_str())
    {
        return Ok(Err(Reject::new(
            "short_id_set",
            "a task's short id never changes",
        )));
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
    if field == "status" && value.is_null() {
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

/// Whether the task `task` is a note: its status was set, to null. One that
/// has none yet is still on its way in, field by field.
fn is_note(tx: &Transaction<'_>, task: &str) -> rusqlite::Result<bool> {
    tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM tasks WHERE id = ?1 AND status IS NULL)
            AND EXISTS (SELECT 1 FROM changes
                        WHERE entity = 'task' AND entity_id = ?1 AND field = 'status')",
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
                return Ok(Err(Reject::new("note_time", "a note takes no time")));
            }
        }
    }

    Ok(Ok(()))
}
