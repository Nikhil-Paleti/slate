//! Interests: reading one with what hangs off it, and the cap on how many
//! can be active. Shared by the REST API and the MCP tools.
//!
//! A task belongs to its project's interest when its project has one, and
//! to its own `interest_id` otherwise. Habits and projects carry their own.

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

use crate::model::ACTIVE_INTEREST_CAP;
use crate::timer::{LIVE, NOW_MS, duration_sql};

/// The live tasks of the interest whose id is `?1`, by the rule above.
const TASKS: &str = "SELECT t.id, t.space_id, t.status, t.number, t.title, t.position,
           t.created_at, t.completed_at
    FROM tasks t LEFT JOIN projects p ON p.id = t.project_id AND p.deleted = 0
    WHERE t.deleted = 0 AND coalesce(p.interest_id, t.interest_id) = ?1";

const WEEK_MS: i64 = 7 * 24 * 60 * 60 * 1000;

/// One live interest, or None.
/// An interest's budget as stored: null, or space id to minutes a week.
fn budget(text: Option<String>) -> Value {
    text.and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null)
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
    let spaces: Vec<String> = c
        .prepare_cached(&format!(
            "SELECT DISTINCT s.key FROM spaces s WHERE s.deleted = 0 AND s.id IN (
                 SELECT space_id FROM ({TASKS})
                 UNION SELECT space_id FROM projects WHERE interest_id = ?1 AND deleted = 0
                 UNION SELECT space_id FROM habits WHERE interest_id = ?1 AND deleted = 0)
             ORDER BY s.position, s.key"
        ))?
        .query_map([id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;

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
            "SELECT count(*) FILTER (WHERE status NOT IN ('done', 'canceled')),
                    count(*) FILTER (WHERE status = 'done')
             FROM ({TASKS})"
        ),
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let projects: i64 = c.query_row(
        "SELECT count(*) FROM projects WHERE interest_id = ?1 AND deleted = 0
           AND status NOT IN ('done', 'canceled')",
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
                "SELECT x.id, s.key, x.number, x.title FROM ({TASKS}) x
                 LEFT JOIN spaces s ON s.id = x.space_id
                 WHERE x.status NOT IN ('done', 'canceled')
                 ORDER BY CASE x.status WHEN 'in_progress' THEN 0 WHEN 'todo' THEN 1 ELSE 2 END,
                          x.position, x.created_at
                 LIMIT 1"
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
             FROM timeentries e JOIN ({TASKS}) x ON x.id = e.task_id
             WHERE {LIVE}",
            d = duration_sql()
        ),
        params![id, WEEK_MS],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let last_done: Option<i64> = c.query_row(
        &format!("SELECT max(completed_at) FROM ({TASKS})"),
        [id],
        |r| r.get(0),
    )?;
    let last_checkin: Option<i64> = c.query_row(
        "SELECT max(k.updated_at) FROM checkins k JOIN habits h ON h.id = k.habit_id
         WHERE h.interest_id = ?1 AND h.deleted = 0 AND k.deleted = 0 AND k.count > 0",
        [id],
        |r| r.get(0),
    )?;

    let o = out.as_object_mut().expect("an object");
    o.insert("spaces".into(), json!(spaces));
    o.insert(
        "counts".into(),
        json!({"open_tasks": open, "done_tasks": done, "projects": projects, "habits": habits}),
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

/// Finds a live interest by id, or by name ignoring case.
pub fn resolve(c: &Connection, name_or_id: &str) -> rusqlite::Result<Option<String>> {
    c.query_row(
        "SELECT id FROM interests WHERE deleted = 0 AND (id = ?1 OR lower(name) = lower(?1))
         ORDER BY id = ?1 DESC LIMIT 1",
        [name_or_id],
        |r| r.get(0),
    )
    .optional()
}

/// The name of the interest a task belongs to, by the rule at the top.
pub fn of_task(c: &Connection, task_id: &str) -> rusqlite::Result<Option<String>> {
    c.query_row(
        "SELECT n.name FROM tasks t
         LEFT JOIN projects p ON p.id = t.project_id AND p.deleted = 0
         JOIN interests n ON n.id = coalesce(p.interest_id, t.interest_id) AND n.deleted = 0
         WHERE t.id = ?1",
        [task_id],
        |r| r.get(0),
    )
    .optional()
}

/// When making `id` active would go past the cap, the names of the
/// interests already active, for the message that says which to park.
pub fn over_cap(c: &Connection, id: &str) -> rusqlite::Result<Option<Vec<String>>> {
    let names: Vec<String> = c
        .prepare_cached(
            "SELECT name FROM interests WHERE deleted = 0 AND state = 'active' AND id <> ?1
             ORDER BY position, created_at",
        )?
        .query_map([id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    Ok((names.len() as i64 >= ACTIVE_INTEREST_CAP).then_some(names))
}

/// The message for a full cap.
pub fn cap_message(active: &[String]) -> String {
    format!(
        "{ACTIVE_INTEREST_CAP} interests are already active ({}); park one first",
        active.join(", ")
    )
}
