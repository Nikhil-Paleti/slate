//! Checklists on tasks: reading a task's items in order, and where a new
//! item goes. Shared by the REST API and the MCP tools.

use rusqlite::{Connection, Row};
use serde_json::{Value, json};

pub const SELECT: &str = "
    SELECT id, task_id, text, done, position, created_at, updated_at
    FROM checkitems
    WHERE deleted = 0";

/// Items in the order the person put them in.
pub const ORDER: &str = " ORDER BY position, created_at, id";

pub fn to_json(r: &Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": r.get::<_, String>(0)?,
        "task_id": r.get::<_, Option<String>>(1)?,
        "text": r.get::<_, String>(2)?,
        "done": r.get::<_, bool>(3)?,
        "position": r.get::<_, String>(4)?,
        "created_at": r.get::<_, i64>(5)?,
        "updated_at": r.get::<_, i64>(6)?,
    }))
}

/// A task's items, in order.
pub fn items(c: &Connection, task_id: &str) -> rusqlite::Result<Vec<Value>> {
    let mut stmt = c.prepare_cached(&format!("{SELECT} AND task_id = ?1{ORDER}"))?;
    stmt.query_map([task_id], to_json)?.collect()
}

/// One item by id, unless it's deleted.
pub fn read(c: &Connection, id: &str) -> rusqlite::Result<Option<Value>> {
    use rusqlite::OptionalExtension;
    c.query_row(&format!("{SELECT} AND id = ?1"), [id], to_json)
        .optional()
}

/// A position after the task's last item, for adding one at the end.
pub fn next_position(c: &Connection, task_id: &str) -> rusqlite::Result<String> {
    let last: Option<String> = c.query_row(
        "SELECT max(position) FROM checkitems WHERE task_id = ?1 AND deleted = 0",
        [task_id],
        |r| r.get(0),
    )?;
    let last = last.unwrap_or_default();
    Ok(crate::order::after(&last).unwrap_or_else(|| format!("{last}i")))
}
