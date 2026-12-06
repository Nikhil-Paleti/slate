//! Checklists on issues: reading an issue's items in order, and where a new
//! item goes. Shared by the REST API and the MCP tools.

use rusqlite::{Connection, Row};
use serde_json::{Value, json};

pub const SELECT: &str = "
    SELECT id, issue_id, text, done, position, created_at, updated_at
    FROM checkitems
    WHERE deleted = 0";

/// Items in the order the person put them in.
pub const ORDER: &str = " ORDER BY position, created_at, id";

pub fn to_json(r: &Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": r.get::<_, String>(0)?,
        "issue_id": r.get::<_, Option<String>>(1)?,
        "text": r.get::<_, String>(2)?,
        "done": r.get::<_, bool>(3)?,
        "position": r.get::<_, String>(4)?,
        "created_at": r.get::<_, i64>(5)?,
        "updated_at": r.get::<_, i64>(6)?,
    }))
}

/// An issue's items, in order.
pub fn items(c: &Connection, issue_id: &str) -> rusqlite::Result<Vec<Value>> {
    let mut stmt = c.prepare_cached(&format!("{SELECT} AND issue_id = ?1{ORDER}"))?;
    stmt.query_map([issue_id], to_json)?.collect()
}

/// One item by id, unless it's deleted.
pub fn read(c: &Connection, id: &str) -> rusqlite::Result<Option<Value>> {
    use rusqlite::OptionalExtension;
    c.query_row(&format!("{SELECT} AND id = ?1"), [id], to_json)
        .optional()
}

/// A position after the issue's last item, for adding one at the end.
pub fn next_position(c: &Connection, issue_id: &str) -> rusqlite::Result<String> {
    let last: Option<String> = c.query_row(
        "SELECT max(position) FROM checkitems WHERE issue_id = ?1 AND deleted = 0",
        [issue_id],
        |r| r.get(0),
    )?;
    let last = last.unwrap_or_default();
    Ok(after(&last).unwrap_or_else(|| format!("{last}i")))
}

const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";

/// A key that sorts after `a`, as the web app's `between(a, null)` makes it
/// (web/src/lib/order.ts). `None` if `a` has characters it wouldn't write.
pub fn after(a: &str) -> Option<String> {
    let digit = |c: u8| DIGITS.iter().position(|&d| d == c);
    let mut out = String::new();
    for i in 0..64 {
        let da = match a.as_bytes().get(i) {
            Some(&c) => digit(c)?,
            None => 0,
        };
        let mid = (da + DIGITS.len()) / 2;
        if mid > da {
            out.push(DIGITS[mid] as char);
            return (out.as_str() > a).then_some(out);
        }
        out.push(DIGITS[da] as char);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::after;

    #[test]
    fn keys_sort_after() {
        assert_eq!(after("").as_deref(), Some("i"));
        assert_eq!(after("i").as_deref(), Some("r"));
        assert_eq!(after("z").as_deref(), Some("zi"));
        assert_eq!(after("A"), None);
    }
}
