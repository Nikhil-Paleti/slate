//! Interests: reading one with what hangs off it. Shared by the REST API
//! and the MCP tools. Nothing caps how many are active: his hours do, and
//! each space's week (src/capacity.rs) shows when a budget goes past them.
//!
//! What an area holds, and which one is a task's main area, is in
//! src/areas.rs. Counts and lists take in everything the area holds; time
//! goes to a task's main area alone, so no hour counts twice. A habit
//! carries one interest of its own.

use std::sync::LazyLock;

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

use crate::archive::task_put_away;
use crate::areas;
use crate::timer::{LIVE, NOW_MS, duration_sql};

/// The live tasks of the interest whose id is `?1`, and whether each was
/// archived itself or with its topic or parent. Notes stay out: they aren't
/// work, so no count of tasks, next step or hour sees them.
static TASKS: LazyLock<String> = LazyLock::new(|| {
    format!(
        "SELECT t.id, t.space_id, t.status, t.number, t.title, t.position,
                t.created_at, t.completed_at, {} AS put_away
         FROM tasks t WHERE t.deleted = 0 AND t.kind = 'task' AND {}",
        task_put_away("t"),
        areas::task_in("t", "?1")
    )
});

/// The tasks of [`TASKS`] whose main area it is: the ones its hours count.
static TIMED: LazyLock<String> = LazyLock::new(|| {
    format!(
        "SELECT t.id FROM tasks t WHERE t.deleted = 0 AND t.kind = 'task' AND {} AND {} = ?1",
        areas::task_in("t", "?1"),
        areas::task_main("t")
    )
});

/// The spaces of the interest's live tasks and notes: a note alone still
/// brings its interest into its space.
static ITEM_SPACES: LazyLock<String> = LazyLock::new(|| {
    format!(
        "SELECT t.space_id FROM tasks t WHERE t.deleted = 0 AND {}",
        areas::task_in("t", "?1")
    )
});

const WEEK_MS: i64 = 7 * 24 * 60 * 60 * 1000;

/// One live interest, or None.
/// An interest's budget as stored: null, or space id to minutes a week.
fn budget(text: Option<String>) -> Value {
    text.and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null)
}

/// The keys of the live spaces an interest reaches through anything linked,
/// in the sidebar's order.
fn reached(c: &Connection, id: &str) -> rusqlite::Result<Vec<String>> {
    c.prepare_cached(&format!(
        "SELECT s.key FROM spaces s
         WHERE s.deleted = 0 AND s.id IN (
             {items}
             UNION SELECT p.space_id FROM projects p WHERE p.deleted = 0 AND {topics}
             UNION SELECT space_id FROM habits WHERE interest_id = ?1 AND deleted = 0)
         ORDER BY s.position, s.key",
        items = *ITEM_SPACES,
        topics = areas::topic_in("p", "?1"),
    ))?
    .query_map([id], |r| r.get(0))?
    .collect()
}

pub fn read(c: &Connection, id: &str) -> rusqlite::Result<Option<Value>> {
    let Some(mut out) = c
        .query_row(
            "SELECT id, name, why, notes, state, color, icon, position, created_at, updated_at,
                    budget
             FROM interests WHERE id = ?1 AND deleted = 0",
            [id],
            |r| {
                Ok(json!({
                    "id": r.get::<_, String>(0)?,
                    "name": r.get::<_, String>(1)?,
                    "why": r.get::<_, String>(2)?,
                    "notes": r.get::<_, String>(3)?,
                    "state": r.get::<_, String>(4)?,
                    "color": r.get::<_, String>(5)?,
                    "icon": r.get::<_, String>(6)?,
                    "position": r.get::<_, String>(7)?,
                    "created_at": r.get::<_, i64>(8)?,
                    "updated_at": r.get::<_, i64>(9)?,
                    "budget": budget(r.get::<_, Option<String>>(10)?),
                }))
            },
        )
        .optional()?
    else {
        return Ok(None);
    };

    // The spaces it reaches, as keys (WRK, PER), through anything linked.
    let spaces = reached(c, id)?;

    // The budget by space key, for agents and the CLI: {"WRK": 240}.
    let mut by_key = serde_json::Map::new();
    if let Some(budget) = out["budget"].as_object() {
        for (space, minutes) in budget {
            let key: Option<String> = c
                .query_row(
                    "SELECT key FROM spaces WHERE id = ?1 AND deleted = 0",
                    [space],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(key) = key {
                by_key.insert(key, minutes.clone());
            }
        }
    }
    out["budget_by_key"] = Value::Object(by_key);

    let (open, done): (i64, i64) = c.query_row(
        &format!(
            "SELECT count(*) FILTER (WHERE status NOT IN ('done', 'canceled') AND NOT put_away),
                    count(*) FILTER (WHERE status = 'done')
             FROM ({})",
            *TASKS
        ),
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let projects: i64 = c.query_row(
        &format!(
            "SELECT count(*) FROM projects p WHERE p.deleted = 0 AND p.archived_at IS NULL
               AND p.status NOT IN ('done', 'canceled') AND {}",
            areas::topic_in("p", "?1")
        ),
        [id],
        |r| r.get(0),
    )?;
    let habits: i64 = c.query_row(
        "SELECT count(*) FROM habits WHERE interest_id = ?1 AND deleted = 0 AND archived = 0",
        [id],
        |r| r.get(0),
    )?;

    // The next step: the first open task, work in progress first.
    let next = c
        .query_row(
            &format!(
                "SELECT x.id, s.key, x.number, x.title FROM ({tasks}) x
                 LEFT JOIN spaces s ON s.id = x.space_id
                 WHERE x.status NOT IN ('done', 'canceled') AND NOT x.put_away
                 ORDER BY CASE x.status WHEN 'in_progress' THEN 0 WHEN 'todo' THEN 1 ELSE 2 END,
                          x.position, x.created_at
                 LIMIT 1",
                tasks = *TASKS
            ),
            [id],
            |r| {
                let key: Option<String> = r.get(1)?;
                let number: Option<i64> = r.get(2)?;
                Ok(json!({
                    "id": r.get::<_, String>(0)?,
                    "identifier": match (key, number) {
                        (Some(k), Some(n)) if !k.is_empty() => Some(format!("{k}-{n}")),
                        _ => None,
                    },
                    "title": r.get::<_, String>(3)?,
                }))
            },
        )
        .optional()?;

    let (total_ms, week_ms, last_time): (i64, i64, Option<i64>) = c.query_row(
        &format!(
            "SELECT coalesce(sum({d}), 0),
                    coalesce(sum({d}) FILTER (WHERE e.started_at >= {NOW_MS} - ?2), 0),
                    max(e.started_at)
             FROM timeentries e JOIN ({timed}) x ON x.id = e.task_id
             WHERE {LIVE}",
            d = duration_sql(),
            timed = *TIMED,
        ),
        params![id, WEEK_MS],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let last_done: Option<i64> = c.query_row(
        &format!("SELECT max(completed_at) FROM ({})", *TASKS),
        [id],
        |r| r.get(0),
    )?;
    let last_checkin: Option<i64> = c.query_row(
        "SELECT max(k.updated_at) FROM checkins k JOIN habits h ON h.id = k.habit_id
         WHERE h.interest_id = ?1 AND h.deleted = 0 AND k.deleted = 0 AND k.count > 0",
        [id],
        |r| r.get(0),
    )?;

    // Its own notes and its topics'.
    let open_notes: i64 = c.query_row(
        &format!(
            "SELECT count(*) FROM tasks t WHERE t.deleted = 0 AND t.kind = 'note'
               AND t.status NOT IN ('done', 'canceled') AND {} AND NOT {}",
            areas::task_in("t", "?1"),
            task_put_away("t")
        ),
        [id],
        |r| r.get(0),
    )?;

    let o = out.as_object_mut().expect("an object");
    o.insert("spaces".into(), json!(spaces));
    o.insert(
        "counts".into(),
        json!({"open_tasks": open, "done_tasks": done, "projects": projects, "habits": habits,
               "open_notes": open_notes}),
    );
    o.insert("next_task".into(), next.unwrap_or(Value::Null));
    o.insert(
        "time".into(),
        json!({"total_ms": total_ms, "week_ms": week_ms}),
    );
    o.insert(
        "last_active_at".into(),
        json!(
            [last_time, last_done, last_checkin]
                .into_iter()
                .flatten()
                .max()
        ),
    );
    Ok(Some(out))
}

/// Live interests, active first, then someday, then archived, each in
/// position order. `state` keeps one state.
pub fn list(c: &Connection, state: Option<&str>) -> rusqlite::Result<Vec<Value>> {
    let ids: Vec<String> = c
        .prepare_cached(
            "SELECT id FROM interests WHERE deleted = 0 AND (?1 IS NULL OR state = ?1)
             ORDER BY CASE state WHEN 'active' THEN 0 WHEN 'someday' THEN 1 ELSE 2 END,
                      position, created_at",
        )?
        .query_map([state], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        out.extend(read(c, &id)?);
    }
    Ok(out)
}

/// Every live interest, as (id, name).
fn names(c: &Connection) -> rusqlite::Result<Vec<(String, String)>> {
    c.prepare_cached("SELECT id, name FROM interests WHERE deleted = 0 ORDER BY position, name")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect()
}

/// Finds a live interest by id or name, as [`crate::resolve::pick`] reads
/// names. When none fits, or more than one does, the error says so and
/// names them.
pub fn resolve(c: &Connection, given: &str) -> rusqlite::Result<Result<String, String>> {
    use crate::resolve::{Pick, either, pick};
    let all = names(c)?;
    Ok(match pick(given, &all, |i| &i.0, |i| vec![&i.1]) {
        Pick::One(i) => Ok(i.0.clone()),
        Pick::None => Err(format!("no area {:?}; see list_areas", given.trim())),
        Pick::Many(m) => Err(format!(
            "{:?} could be the area {}; give more of the name",
            given.trim(),
            either(m.iter().map(|i| &i.1))
        )),
    })
}

/// The live interest called `name` (the whole name), if one is: for "is
/// this name taken?".
pub fn named(c: &Connection, name: &str) -> rusqlite::Result<Option<String>> {
    use crate::resolve::{Pick, exact};
    let all = names(c)?;
    Ok(match exact(name, &all, |i| &i.0, |i| vec![&i.1]) {
        Pick::One(i) => Some(i.0.clone()),
        Pick::Many(m) => m.first().map(|i| i.0.clone()),
        Pick::None => None,
    })
}

/// The names of the interests a task or note is in, its main area first.
pub fn of_task(c: &Connection, task_id: &str) -> rusqlite::Result<Vec<String>> {
    c.prepare_cached(&format!(
        "SELECT n.name FROM tasks t JOIN json_each({}) a JOIN interests n ON n.id = a.value
         WHERE t.id = ?1 ORDER BY a.key",
        areas::task_all("t")
    ))?
    .query_map([task_id], |r| r.get(0))?
    .collect()
}
