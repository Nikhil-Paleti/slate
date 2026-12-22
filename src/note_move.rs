//! Migration 19: every note becomes a task of kind note, so notes and tasks
//! share one list, one editor and one sync path.
//!
//! The note's text becomes the title and its link the description. A ticked
//! note is done and the rest are in Todo. A project's note goes in the
//! project's space; an interest's note goes in the first space the interest
//! reaches (the sidebar's order), or the first space if it reaches none.
//! Within each project or interest, pinned notes come first, then the
//! person's order. The note's created time is kept.
//!
//! The rows are written as changes from slate itself, so devices pull them
//! like any other write. The notes table stays until migration 21 drops it.
//! This code reads only SQL and task fields, so it keeps working after the
//! notes code is gone.

use rusqlite::{OptionalExtension, Transaction};
use serde_json::{Value, json};

use crate::engine::{self, LocalWriter};
use crate::model::Entity;

struct Note {
    id: String,
    project_id: Option<String>,
    interest_id: Option<String>,
    text: String,
    url: String,
    done: bool,
    created_at: i64,
}

/// Moves the notes, returning one line per note for `slate migrate`.
pub fn notes_to_tasks(tx: &Transaction<'_>) -> anyhow::Result<Vec<String>> {
    // Each project's or interest's notes together, pinned first, in order.
    let notes: Vec<Note> = tx
        .prepare(
            "SELECT id, project_id, interest_id, text, url, done, created_at FROM notes
             WHERE deleted = 0
             ORDER BY project_id IS NULL, project_id, interest_id,
                      pinned DESC, position, created_at, id",
        )?
        .query_map([], |r| {
            Ok(Note {
                id: r.get(0)?,
                project_id: r.get(1)?,
                interest_id: r.get(2)?,
                text: r.get(3)?,
                url: r.get(4)?,
                done: r.get(5)?,
                created_at: r.get(6)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    if notes.is_empty() {
        return Ok(Vec::new());
    }
    engine::write_in_migration(tx, |w| {
        let mut said = Vec::with_capacity(notes.len());
        let mut parent: Option<(Option<String>, Option<String>)> = None;
        let mut position = String::new();
        for note in &notes {
            let this = (note.project_id.clone(), note.interest_id.clone());
            if parent.as_ref() != Some(&this) {
                parent = Some(this);
                position.clear();
            }
            position = crate::order::after(&position).unwrap_or_default();
            said.push(move_one(w, note, &position)?);
        }
        Ok(said)
    })
}

fn move_one(w: &mut LocalWriter<'_>, note: &Note, position: &str) -> anyhow::Result<String> {
    let tx = w.tx();
    let (space, home) = if let Some(project) = &note.project_id {
        let (space, name): (String, String) = tx.query_row(
            "SELECT space_id, name FROM projects WHERE id = ?1",
            [project],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        (space, format!("project {name:?}"))
    } else if let Some(interest) = &note.interest_id {
        let name: String = tx
            .query_row(
                "SELECT name FROM interests WHERE id = ?1",
                [interest],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or_default();
        let space = interest_space(tx, interest)?.or(first_space(tx)?);
        let Some(space) = space else {
            anyhow::bail!("note {} has no space to go to", note.id);
        };
        (space, format!("interest {name:?}"))
    } else {
        anyhow::bail!("note {} has no project or interest", note.id);
    };

    let id = format!("note-{}", note.id);
    let title = if note.text.trim().is_empty() {
        note.url.clone()
    } else {
        note.text.clone()
    };
    let status = if note.done { "done" } else { "todo" };
    let fields: [(&str, Value); 14] = [
        ("space_id", json!(space)),
        ("kind", json!("note")),
        ("title", json!(title)),
        ("description", json!(note.url)),
        ("status", json!(status)),
        ("project_id", json!(note.project_id)),
        ("interest_id", json!(note.interest_id)),
        ("parent_id", Value::Null),
        ("priority", json!(0)),
        ("labels", json!([])),
        ("due", Value::Null),
        ("estimate", Value::Null),
        ("do_on", Value::Null),
        ("position", json!(position)),
    ];
    for (field, value) in fields {
        w.set(Entity::Task, &id, field, value)?;
    }
    w.set(Entity::Task, &id, "deleted", json!(false))?;
    let tx = w.tx();
    tx.execute(
        "UPDATE tasks SET created_at = ?1 WHERE id = ?2",
        rusqlite::params![note.created_at, id],
    )?;
    let key: String = tx.query_row(
        "SELECT s.key || '-' || t.number FROM tasks t JOIN spaces s ON s.id = t.space_id
         WHERE t.id = ?1",
        [&id],
        |r| r.get(0),
    )?;
    Ok(format!("{key} {status:<4} {title:?} (note in {home})"))
}

/// The first live space the interest's work is in, in the sidebar's order.
/// It asks the schema as it stood at this migration: an interest per row.
fn interest_space(tx: &Transaction<'_>, interest: &str) -> rusqlite::Result<Option<String>> {
    tx.query_row(
        "SELECT s.id FROM spaces s WHERE s.deleted = 0 AND s.id IN (
             SELECT t.space_id FROM tasks t
             LEFT JOIN projects p ON p.id = t.project_id AND p.deleted = 0
             WHERE t.deleted = 0
               AND CASE WHEN p.id IS NOT NULL THEN p.interest_id ELSE t.interest_id END = ?1
             UNION SELECT space_id FROM projects WHERE interest_id = ?1 AND deleted = 0
             UNION SELECT space_id FROM habits WHERE interest_id = ?1 AND deleted = 0)
         ORDER BY s.position, s.key LIMIT 1",
        [interest],
        |r| r.get(0),
    )
    .optional()
}

/// The first live space in the sidebar's order, if there is one.
fn first_space(tx: &Transaction<'_>) -> rusqlite::Result<Option<String>> {
    tx.query_row(
        "SELECT id FROM spaces WHERE deleted = 0 ORDER BY position, key LIMIT 1",
        [],
        |r| r.get(0),
    )
    .optional()
}
