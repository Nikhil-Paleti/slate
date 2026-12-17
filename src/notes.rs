//! Notes on projects and interests: reading them in order, and where a new
//! note goes. Shared by the REST API and the MCP tools.

use rusqlite::{Connection, OptionalExtension, Row};
use serde_json::{Value, json};

pub const SELECT: &str = "
    SELECT id, project_id, interest_id, text, url, done, pinned, position,
           created_at, updated_at
    FROM notes
    WHERE deleted = 0";

/// Pinned notes first, then the rest in the order the person put them in.
pub const ORDER: &str = " ORDER BY pinned DESC, position, created_at, id";

/// Which kind of row a note hangs off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Parent {
    Project,
    Interest,
}

impl Parent {
    /// The notes column that holds the parent's id.
    pub fn column(self) -> &'static str {
        match self {
            Parent::Project => "project_id",
            Parent::Interest => "interest_id",
        }
    }
}

pub fn to_json(r: &Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": r.get::<_, String>(0)?,
        "project_id": r.get::<_, Option<String>>(1)?,
        "interest_id": r.get::<_, Option<String>>(2)?,
        "text": r.get::<_, String>(3)?,
        "url": r.get::<_, String>(4)?,
        "done": r.get::<_, bool>(5)?,
        "pinned": r.get::<_, bool>(6)?,
        "position": r.get::<_, String>(7)?,
        "created_at": r.get::<_, i64>(8)?,
        "updated_at": r.get::<_, i64>(9)?,
    }))
}

/// A project's or interest's notes, in order.
pub fn list(c: &Connection, parent: Parent, id: &str) -> rusqlite::Result<Vec<Value>> {
    let col = parent.column();
    let mut stmt = c.prepare_cached(&format!("{SELECT} AND {col} = ?1{ORDER}"))?;
    stmt.query_map([id], to_json)?.collect()
}

/// One note by id, unless it's deleted.
pub fn read(c: &Connection, id: &str) -> rusqlite::Result<Option<Value>> {
    c.query_row(&format!("{SELECT} AND id = ?1"), [id], to_json)
        .optional()
}

/// A position after the parent's last note, for adding one at the end.
pub fn next_position(c: &Connection, parent: Parent, id: &str) -> rusqlite::Result<String> {
    let col = parent.column();
    let last: Option<String> = c.query_row(
        &format!("SELECT max(position) FROM notes WHERE {col} = ?1 AND deleted = 0"),
        [id],
        |r| r.get(0),
    )?;
    let last = last.unwrap_or_default();
    Ok(crate::order::after(&last).unwrap_or_else(|| format!("{last}i")))
}

/// How many open (not done) notes the parent has.
pub fn open_count(c: &Connection, parent: Parent, id: &str) -> rusqlite::Result<i64> {
    let col = parent.column();
    c.query_row(
        &format!(
            "SELECT (SELECT count(*) FROM notes WHERE {col} = ?1 AND deleted = 0 AND done = 0)
                  + (SELECT count(*) FROM tasks WHERE {col} = ?1 AND deleted = 0
                     AND kind = 'note' AND status NOT IN ('done', 'canceled'))"
        ),
        [id],
        |r| r.get(0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        crate::db::Db::open_in_memory().unwrap().into_connection()
    }

    fn note(
        c: &Connection,
        id: &str,
        project: Option<&str>,
        interest: Option<&str>,
        pos: &str,
        pinned: bool,
        done: bool,
    ) {
        c.execute(
            "INSERT INTO notes (id, project_id, interest_id, text, position, pinned, done,
                                created_at, updated_at)
             VALUES (?1, ?2, ?3, ?1, ?4, ?5, ?6, 0, 0)",
            rusqlite::params![id, project, interest, pos, pinned, done],
        )
        .unwrap();
    }

    #[test]
    fn notes_read_in_order_with_pins_first() {
        let c = db();
        note(&c, "a", Some("p"), None, "i", false, false);
        note(&c, "b", Some("p"), None, "r", true, false);
        note(&c, "c", Some("p"), None, "u", false, true);
        note(&c, "d", None, Some("rl"), "i", false, false);
        c.execute("UPDATE notes SET deleted = 1 WHERE id = 'c'", [])
            .unwrap();
        note(&c, "e", Some("p"), None, "x", false, true);

        let ids: Vec<String> = list(&c, Parent::Project, "p")
            .unwrap()
            .iter()
            .map(|n| n["id"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(ids, ["b", "a", "e"]);
        assert_eq!(list(&c, Parent::Interest, "rl").unwrap().len(), 1);
        assert_eq!(open_count(&c, Parent::Project, "p").unwrap(), 2);
        assert!(read(&c, "c").unwrap().is_none());
        assert_eq!(read(&c, "e").unwrap().unwrap()["done"], true);
        assert_eq!(next_position(&c, Parent::Project, "p").unwrap(), "y");
        assert_eq!(next_position(&c, Parent::Interest, "none").unwrap(), "i");
    }
}
