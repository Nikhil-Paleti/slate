//! Links between tasks: reading a task's links and finding one that's
//! already there. Shared by the REST API and the MCP tools.

use rusqlite::{Connection, OptionalExtension, Row};
use serde_json::{Value, json};

use crate::engine::{LocalWriter, stable_id};
use crate::model::Entity;

/// A link's id, worked out from its two tasks and its kind, so the same
/// link made on two devices is one row. `relates` has no direction, so its
/// two tasks go in sorted order.
pub fn link_id(from: &str, to: &str, kind: &str) -> String {
    let (a, b) = if kind == "relates" && to < from {
        (to, from)
    } else {
        (from, to)
    };
    stable_id("link", &format!("{a}|{b}|{kind}"))
}

/// Makes a link inside an open write, or brings a removed one back, and
/// returns its id. A link that's already there is left as it is.
pub fn save_in(
    w: &mut LocalWriter<'_>,
    from: &str,
    to: &str,
    kind: &str,
) -> anyhow::Result<String> {
    if let Some(id) = existing(w.tx(), from, to, kind)? {
        return Ok(id);
    }
    let id = link_id(from, to, kind);
    let made: bool = w.tx().query_row(
        "SELECT EXISTS (SELECT 1 FROM links WHERE id = ?1 AND from_id IS NOT NULL)",
        [&id],
        |r| r.get(0),
    )?;
    // A removed link comes back with the tasks it had. A new one has its
    // ends in the order its id uses, so `relates` made from either end, on
    // any device, writes the same values.
    if !made {
        let (from, to) = if kind == "relates" && to < from {
            (to, from)
        } else {
            (from, to)
        };
        w.set(Entity::Link, &id, "from_id", json!(from))?;
        w.set(Entity::Link, &id, "to_id", json!(to))?;
        w.set(Entity::Link, &id, "kind", json!(kind))?;
    }
    w.set(Entity::Link, &id, "deleted", json!(false))?;
    Ok(id)
}

/// What a link means seen from one of its tasks: `blocks` and `blocked_by`,
/// `relates` both ways, `source_of` and `came_from`.
pub fn role(kind: &str, outgoing: bool) -> &'static str {
    match (kind, outgoing) {
        ("blocks", true) => "blocks",
        ("blocks", false) => "blocked_by",
        ("source", true) => "source_of",
        ("source", false) => "came_from",
        _ => "relates",
    }
}

fn link_json(r: &Row<'_>, task_id: &str) -> rusqlite::Result<Value> {
    let kind: String = r.get(1)?;
    let from: String = r.get(2)?;
    let key: Option<String> = r.get(5)?;
    let number: Option<i64> = r.get(6)?;
    Ok(json!({
        "id": r.get::<_, String>(0)?,
        "kind": kind,
        "role": role(&kind, from == task_id),
        "task": {
            "id": r.get::<_, String>(4)?,
            "identifier": key.zip(number).map(|(k, n)| format!("{k}-{n}")),
            "title": r.get::<_, String>(7)?,
            "status": r.get::<_, String>(8)?,
            "kind": r.get::<_, String>(9)?,
            "space_id": r.get::<_, Option<String>>(10)?,
        },
    }))
}

/// A task's links, oldest first, each with the task at its other end.
/// Links to a deleted task are left out.
pub fn of_task(c: &Connection, task_id: &str) -> rusqlite::Result<Vec<Value>> {
    let mut stmt = c.prepare_cached(
        "SELECT l.id, l.kind, l.from_id, l.to_id, o.id, s.key, o.number, o.title, o.status, o.kind,
                o.space_id
         FROM links l
         JOIN tasks o ON o.id = CASE WHEN l.from_id = ?1 THEN l.to_id ELSE l.from_id END
         LEFT JOIN spaces s ON s.id = o.space_id
         WHERE l.deleted = 0 AND o.deleted = 0 AND (l.from_id = ?1 OR l.to_id = ?1)
         ORDER BY l.created_at, l.id",
    )?;
    stmt.query_map([task_id], |r| link_json(r, task_id))?
        .collect()
}

/// One live link by id, as `id`, `from_id`, `to_id` and `kind`.
pub fn read(c: &Connection, id: &str) -> rusqlite::Result<Option<Value>> {
    c.query_row(
        "SELECT id, from_id, to_id, kind FROM links WHERE id = ?1 AND deleted = 0",
        [id],
        |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "from_id": r.get::<_, Option<String>>(1)?,
                "to_id": r.get::<_, Option<String>>(2)?,
                "kind": r.get::<_, String>(3)?,
            }))
        },
    )
    .optional()
}

/// A live link that already says the same thing: the same two tasks and
/// kind, either way round for `relates`.
pub fn existing(
    c: &Connection,
    from: &str,
    to: &str,
    kind: &str,
) -> rusqlite::Result<Option<String>> {
    c.query_row(
        "SELECT id FROM links WHERE deleted = 0 AND kind = ?3
           AND ((from_id = ?1 AND to_id = ?2) OR (?3 = 'relates' AND from_id = ?2 AND to_id = ?1))
         ORDER BY created_at, id LIMIT 1",
        [from, to, kind],
        |r| r.get(0),
    )
    .optional()
}

#[cfg(test)]
mod tests {
    use super::link_id;

    #[test]
    fn link_ids_are_worked_out_the_same_way_everywhere() {
        let id = link_id("a", "b", "blocks");
        assert_eq!(id, link_id("a", "b", "blocks"));
        assert!(id.starts_with("link_") && id.len() == 37, "{id}");
        assert!(crate::model::valid_id(&id));
        assert_ne!(id, link_id("b", "a", "blocks"));
        assert_ne!(id, link_id("a", "b", "source"));
        assert_eq!(link_id("a", "b", "relates"), link_id("b", "a", "relates"));
    }
}
