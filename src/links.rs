//! Links between tasks: one blocks the other, or the two are related. Two
//! tasks have one connection, and blocking wins when they have a link of
//! each. Shared by the REST API and the MCP tools.
//!
//! `source` ("led to") is a kind from before. Its rows stay as they were
//! written and read as related, so one that syncs late is right too.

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

/// What a stored kind says today: `source` is related.
pub fn shown(kind: &str) -> &str {
    match kind {
        "source" => "relates",
        kind => kind,
    }
}

/// A live link between two tasks.
struct Between {
    id: String,
    kind: String,
    from: String,
}

/// Every live link between two tasks, oldest first.
fn between(c: &Connection, one: &str, other: &str) -> rusqlite::Result<Vec<Between>> {
    c.prepare_cached(
        "SELECT id, kind, from_id FROM links
         WHERE deleted = 0 AND ((from_id = ?1 AND to_id = ?2) OR (from_id = ?2 AND to_id = ?1))
         ORDER BY created_at, id",
    )?
    .query_map([one, other], |r| {
        Ok(Between {
            id: r.get(0)?,
            kind: r.get(1)?,
            from: r.get(2)?,
        })
    })?
    .collect()
}

/// Whether two tasks are connected, either way.
pub fn connected(c: &Connection, one: &str, other: &str) -> rusqlite::Result<bool> {
    Ok(!between(c, one, other)?.is_empty())
}

/// Connects two tasks this way, in place of how they were, and returns the
/// link's id. A removed link comes back, and one that already says it is
/// left as it is.
pub fn save_in(
    w: &mut LocalWriter<'_>,
    from: &str,
    to: &str,
    kind: &str,
) -> anyhow::Result<String> {
    let kind = shown(kind);
    let now = between(w.tx(), from, to)?;
    let id = match existing(w.tx(), from, to, kind)? {
        Some(id) => id,
        None => make_in(w, from, to, kind)?,
    };
    for l in now.iter().filter(|l| l.id != id) {
        w.set(Entity::Link, &l.id, "deleted", json!(true))?;
    }
    Ok(id)
}

fn make_in(w: &mut LocalWriter<'_>, from: &str, to: &str, kind: &str) -> anyhow::Result<String> {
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

/// Takes the connection between two tasks away, however many links it is.
/// With `kind`, only if that's what it is. Whether there was one.
pub fn remove_in(
    w: &mut LocalWriter<'_>,
    one: &str,
    other: &str,
    kind: Option<&str>,
) -> anyhow::Result<bool> {
    let now = between(w.tx(), one, other)?;
    let is = match now.iter().any(|l| l.kind == "blocks") {
        true => "blocks",
        false => "relates",
    };
    if now.is_empty() || kind.is_some_and(|k| shown(k) != is) {
        return Ok(false);
    }
    for l in &now {
        w.set(Entity::Link, &l.id, "deleted", json!(true))?;
    }
    Ok(true)
}

/// What a link means seen from one of its tasks: `blocks`, `blocked_by` or
/// `relates`.
pub fn role(kind: &str, outgoing: bool) -> &'static str {
    match (kind, outgoing) {
        ("blocks", true) => "blocks",
        ("blocks", false) => "blocked_by",
        _ => "relates",
    }
}

fn link_json(r: &Row<'_>, task_id: &str) -> rusqlite::Result<Value> {
    let kind: String = r.get(1)?;
    let from: String = r.get(2)?;
    Ok(json!({
        "id": r.get::<_, String>(0)?,
        "kind": shown(&kind),
        "role": role(&kind, from == task_id),
        "task": {
            "id": r.get::<_, String>(4)?,
            "short_id": r.get::<_, Option<String>>(5)?,
            "old_id": r.get::<_, Option<String>>(6)?,
            "title": r.get::<_, String>(7)?,
            "status": r.get::<_, Option<String>>(8)?,
            "spaces": serde_json::from_str::<Value>(&r.get::<_, String>(9)?).unwrap_or_default(),
        },
    }))
}

/// What a task is connected to, oldest first: each task once, blocking
/// before related. Deleted tasks are left out.
pub fn of_task(c: &Connection, task_id: &str) -> rusqlite::Result<Vec<Value>> {
    let mut stmt = c.prepare_cached(&format!(
        "SELECT l.id, l.kind, l.from_id, l.to_id, o.id, o.short_id, o.old_id, o.title, o.status,
                {}
         FROM links l
         JOIN tasks o ON o.id = CASE WHEN l.from_id = ?1 THEN l.to_id ELSE l.from_id END
         WHERE l.deleted = 0 AND o.deleted = 0 AND (l.from_id = ?1 OR l.to_id = ?1)
         ORDER BY l.created_at, l.id",
        crate::space_items::task_all("o")
    ))?;
    let mut out: Vec<Value> = Vec::new();
    for link in stmt.query_map([task_id], |r| link_json(r, task_id))? {
        let link = link?;
        match out
            .iter_mut()
            .find(|l| l["task"]["id"] == link["task"]["id"])
        {
            None => out.push(link),
            Some(seen) if seen["kind"] == "relates" && link["kind"] == "blocks" => *seen = link,
            Some(_) => {}
        }
    }
    Ok(out)
}

/// SQL for whether the task `t` is related to the one whose id is `other`.
/// Blocking wins, so two tasks where one blocks the other aren't.
pub fn related_sql(t: &str, other: &str) -> String {
    let joins = |l: &str| {
        format!(
            "{l}.deleted = 0 AND (({l}.from_id = {t}.id AND {l}.to_id = {other})
                               OR ({l}.to_id = {t}.id AND {l}.from_id = {other}))"
        )
    };
    format!(
        "(EXISTS (SELECT 1 FROM links l WHERE {})
          AND NOT EXISTS (SELECT 1 FROM links b WHERE b.kind = 'blocks' AND {}))",
        joins("l"),
        joins("b")
    )
}

/// What is in the way of a task: from the links `l` into it, the tasks `b`
/// they come from that are still open and not archived.
const IN_THE_WAY: &str = "FROM links l JOIN tasks b ON b.id = l.from_id
     WHERE l.deleted = 0 AND l.kind = 'blocks' AND b.deleted = 0 AND b.archived_at IS NULL
       AND b.status IN ('backlog', 'todo', 'in_progress')";

/// SQL for whether the task `t` is open and something is in its way.
pub fn blocked_sql(t: &str) -> String {
    format!(
        "(coalesce({t}.status, '') IN ('backlog', 'todo', 'in_progress')
          AND EXISTS (SELECT 1 {IN_THE_WAY} AND l.to_id = {t}.id))"
    )
}

/// The short ids of what is in a task's way, oldest link first.
pub fn blockers(c: &Connection, task_id: &str) -> rusqlite::Result<Vec<String>> {
    c.prepare_cached(&format!(
        "SELECT coalesce(b.short_id, b.id) {IN_THE_WAY} AND l.to_id = ?1
         ORDER BY l.created_at, l.id"
    ))?
    .query_map([task_id], |r| r.get(0))?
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
                "kind": shown(&r.get::<_, String>(3)?),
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
    let kind = shown(kind);
    let says = |l: &Between| shown(&l.kind) == kind && (kind == "relates" || l.from == from);
    Ok(between(c, from, to)?.into_iter().find(says).map(|l| l.id))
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
