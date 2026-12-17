//! Migration 20: a task in a project takes its project's interest, so any
//! interest of its own is cleared. Reads already used the project's; this
//! drops the stale value so every device and agent sees one answer.
//!
//! The clears are written as changes from slate itself, so devices pull
//! them like any other write. This code reads only SQL and task fields, so
//! it keeps working as the rest of the code changes.

use rusqlite::Transaction;
use serde_json::Value;

use crate::engine;
use crate::model::Entity;

/// Clears the own interest of each task in a live project, returning one
/// line per task for `slate migrate`.
pub fn tasks_follow_projects(tx: &Transaction<'_>) -> anyhow::Result<Vec<String>> {
    let rows: Vec<(String, String, String, String)> = tx
        .prepare(
            "SELECT t.id, coalesce(s.key || '-' || t.number, t.id), t.title, p.name
             FROM tasks t
             JOIN projects p ON p.id = t.project_id AND p.deleted = 0
             LEFT JOIN spaces s ON s.id = t.space_id
             WHERE t.deleted = 0 AND t.interest_id IS NOT NULL
             ORDER BY s.key, t.number, t.id",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<Result<_, _>>()?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    engine::write_in_migration(tx, |w| {
        let mut said = Vec::with_capacity(rows.len());
        for (id, short, title, project) in rows {
            w.set(Entity::Task, &id, "interest_id", Value::Null)?;
            said.push(format!(
                "{short} {title:?} follows its project {project:?}'s interest now"
            ));
        }
        Ok(said)
    })
}
