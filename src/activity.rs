//! When tasks and notes changed, and who changed them: a small record that
//! only grows, for the review of a period (src/review).
//!
//! The change engine calls [`record`] for each change it accepts, wherever
//! it came from, and it counts at the time it was made: an edit from a
//! device that was offline lands on the hour he made it. An edit that lost
//! to a newer one changed nothing, so it isn't here. This file alone reads
//! and writes the table, so it can move to a store of its own.

use std::collections::HashMap;

use rusqlite::{Connection, Transaction, params};

use crate::agent_log::unset;
use crate::engine::{Author, SERVER_NODE};
use crate::hlc::Hlc;

/// The fields that say which day a task is planned for, and the last one if
/// it takes several.
const PLANNED: [&str; 2] = ["do_on", "do_until"];

/// The date a turn of a repeating task stands for: another one is another
/// turn, with plans of its own.
const TURN: &str = "repeat_day";

/// The fields whose values are kept, before and after: every change of
/// these has its row.
const KEPT: [&str; 4] = [PLANNED[0], PLANNED[1], "status", TURN];

/// What's set this soon after a task is made is part of making it.
const MAKING_MS: i64 = 1000;

/// Changes to a task by the same person this close together are one update:
/// typing a description saves it several times.
const ONE_UPDATE_MS: i64 = 5 * 60 * 1000;

/// Keeps a change to a task's own field, with values as JSON text and `old`
/// None if it was never set. Its order in a list isn't kept, since one drag
/// can change that for many tasks.
pub fn record(
    tx: &Transaction<'_>,
    task: &str,
    field: &str,
    (old, value): (Option<&str>, &str),
    stamp: &Hlc,
    author: &Author,
) -> rusqlite::Result<()> {
    if matches!(
        field,
        "position" | "notes_position" | "short_id" | "old_id" | "deleted" | "missed_on"
    ) {
        return Ok(());
    }
    let old = old.map_or_else(|| unset(field).to_string(), str::to_owned);
    if old == value {
        return Ok(());
    }
    let values = KEPT.contains(&field).then_some((old.as_str(), value));
    add(tx, task, field, values, stamp.ms as i64, author)
}

/// Keeps a change to something of a task's: its `checklist` or its `time`.
pub fn record_part(
    tx: &Transaction<'_>,
    task: &str,
    part: &str,
    stamp: &Hlc,
    author: &Author,
) -> rusqlite::Result<()> {
    add(tx, task, part, None, stamp.ms as i64, author)
}

fn add(
    tx: &Transaction<'_>,
    task: &str,
    field: &str,
    values: Option<(&str, &str)>,
    at: i64,
    author: &Author,
) -> rusqlite::Result<()> {
    // What slate does by itself is nobody's activity, but moving a missed
    // turn to its next date ends a plan.
    let slate = author.user == SERVER_NODE;
    if slate && !PLANNED.contains(&field) && field != TURN {
        return Ok(());
    }
    let agent = match slate {
        true => Some(SERVER_NODE),
        false => author.agent.as_deref(),
    };
    let making: bool = tx
        .prepare_cached(
            "SELECT NOT EXISTS (SELECT 1 FROM tasks WHERE id = ?1 AND ?2 - created_at > ?3)",
        )?
        .query_row(params![task, at, MAKING_MS], |r| r.get(0))?;
    if making {
        return Ok(());
    }
    if values.is_none() {
        let same: bool = tx
            .prepare_cached(
                "SELECT EXISTS (SELECT 1 FROM task_activity
                    WHERE at BETWEEN ?1 - ?2 AND ?1 + ?2
                      AND task_id = ?3 AND field = ?4 AND agent IS ?5)",
            )?
            .query_row(params![at, ONE_UPDATE_MS, task, field, agent], |r| r.get(0))?;
        if same {
            return Ok(());
        }
    }
    tx.prepare_cached(
        "INSERT INTO task_activity (task_id, at, field, old, value, agent)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?
    .execute(params![
        task,
        at,
        field,
        values.map(|v| v.0),
        values.map(|v| v.1),
        agent
    ])?;
    Ok(())
}

/// Since when changes are kept, Unix ms.
pub fn since(c: &Connection) -> rusqlite::Result<i64> {
    c.query_row("SELECT min(at) FROM task_activity_since", [], |r| r.get(0))
}

/// One sitting of changes to a task, by one person or agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    pub task: String,
    pub at: i64,
    pub agent: Option<String>,
}

/// The updates in `[from, to)`, oldest first: changes to a task close
/// together count once, at the first. Finishing one isn't an update, and
/// neither is what slate moved.
pub fn updates(c: &Connection, from: i64, to: i64) -> rusqlite::Result<Vec<Update>> {
    let mut stmt = c.prepare(
        "SELECT task_id, at, agent FROM task_activity
         WHERE at >= ?1 AND at < ?2 AND NOT (field = 'status' AND value = '\"done\"')
           AND agent IS NOT ?3
         ORDER BY at, id",
    )?;
    let mut rows = stmt.query(params![from, to, SERVER_NODE])?;
    let mut last: HashMap<(String, Option<String>), i64> = HashMap::new();
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        let (task, at, agent): (String, i64, Option<String>) = (r.get(0)?, r.get(1)?, r.get(2)?);
        let before = last.insert((task.clone(), agent.clone()), at);
        if before.is_none_or(|b| at - b > ONE_UPDATE_MS) {
            out.push(Update { task, at, agent });
        }
    }
    Ok(out)
}

/// Which of a task's days changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Day {
    /// The one it's planned for, or the first of several.
    First,
    /// The last of several.
    Last,
    /// The date its turn stands for: it's another turn from here on.
    Turn,
}

/// A task's planned day changing: days are YYYY-MM-DD, or None for no day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replan {
    pub at: i64,
    pub which: Day,
    pub old: Option<String>,
    pub new: Option<String>,
}

/// Every change of a planned day from `from` on, by task, oldest first.
pub fn replans(c: &Connection, from: i64) -> rusqlite::Result<HashMap<String, Vec<Replan>>> {
    let day = |json: Option<String>| json.and_then(|j| serde_json::from_str(&j).ok().flatten());
    let mut stmt = c.prepare(
        "SELECT task_id, at, field, old, value FROM task_activity
         WHERE at >= ?1 AND field IN (?2, ?3, ?4) ORDER BY at, id",
    )?;
    let mut rows = stmt.query(params![from, PLANNED[0], PLANNED[1], TURN])?;
    let mut out: HashMap<String, Vec<Replan>> = HashMap::new();
    while let Some(r) = rows.next()? {
        out.entry(r.get(0)?).or_default().push(Replan {
            at: r.get(1)?,
            which: match r.get::<_, String>(2)?.as_str() {
                "do_on" => Day::First,
                "do_until" => Day::Last,
                _ => Day::Turn,
            },
            old: day(r.get(3)?),
            new: day(r.get(4)?),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{OWNER, TestApp};
    use axum::http::Method;
    use serde_json::{Value, json};

    const MIN: i64 = 60_000;

    fn who(agent: &str) -> [(&'static str, &str); 3] {
        [
            ("x-auth-user", OWNER),
            ("x-auth-agent", agent),
            ("x-auth-scope", "read-write"),
        ]
    }

    /// A push from a device: each change at `ago` ms before now.
    async fn push(app: &TestApp, agent: &str, changes: &[(&str, &str, &str, Value, i64)]) {
        let now = crate::hlc::wall_ms() as i64;
        let changes: Vec<Value> = changes
            .iter()
            .enumerate()
            .map(|(n, (entity, id, field, value, ago))| {
                let stamp = Hlc {
                    ms: (now - ago) as u64,
                    counter: n as u32,
                    node: "mac".into(),
                };
                json!({"entity": entity, "id": id, "field": field, "value": value, "hlc": stamp.to_string()})
            })
            .collect();
        let body = json!({"client_id": "mac", "changes": changes});
        let (status, out) = app
            .request_with(Method::POST, "/api/v2/sync/push", Some(body), &who(agent))
            .await;
        assert!(status.is_success(), "{out}");
        for r in out["results"].as_array().unwrap() {
            assert_ne!(r["result"], "rejected", "{out}");
        }
    }

    /// Each row as `field agent old>new minutes-ago`.
    async fn rows(app: &TestApp) -> Vec<String> {
        app.engine
            .db
            .call(|c| {
                let now = crate::hlc::wall_ms() as i64;
                Ok(c.prepare(
                    "SELECT field, agent, old, value, at FROM task_activity ORDER BY at, id",
                )?
                .query_map([], |r| {
                    let text = |v: Option<String>| v.unwrap_or_else(|| "-".into());
                    Ok(format!(
                        "{} {} {}>{} {}",
                        r.get::<_, String>(0)?,
                        text(r.get(1)?),
                        text(r.get(2)?),
                        text(r.get(3)?),
                        (now - r.get::<_, i64>(4)? + MIN / 2) / MIN
                    ))
                })?
                .collect::<Result<_, _>>()?)
            })
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn keeps_changes_at_the_time_they_were_made() {
        let app = TestApp::with_proxy().await;
        push(
            &app,
            "-",
            &[
                ("task", "t", "title", json!("Tile"), 100 * MIN),
                ("task", "t", "do_on", json!("2026-05-11"), 100 * MIN),
                // Offline since then: these get here late, at their own times.
                ("task", "t", "description", json!("a"), 60 * MIN),
                ("task", "t", "description", json!("ab"), 58 * MIN),
                ("task", "t", "do_on", json!("2026-05-12"), 50 * MIN),
                ("task", "t", "do_on", json!("2026-05-12"), 45 * MIN),
                ("task", "t", "position", json!("m"), 40 * MIN),
                ("checkitem", "c", "text", json!("Glue"), 30 * MIN),
                ("checkitem", "c", "task_id", json!("t"), 30 * MIN),
                ("checkitem", "c", "done", json!(true), 20 * MIN),
            ],
        )
        .await;
        push(
            &app,
            "Codex",
            &[("task", "t", "priority", json!(2), 10 * MIN)],
        )
        .await;
        // Older than what's there: it lost, so nothing changed.
        push(&app, "-", &[("task", "t", "priority", json!(1), 15 * MIN)]).await;
        assert_eq!(
            rows(&app).await,
            [
                "description - ->- 60",
                "do_on - \"2026-05-11\">\"2026-05-12\" 50",
                "checklist - ->- 30",
                "checklist - ->- 20",
                "priority Codex ->- 10",
            ]
        );
    }

    #[tokio::test]
    async fn a_sitting_is_one_update_and_slates_own_changes_are_none() {
        let app = TestApp::with_proxy().await;
        push(
            &app,
            "-",
            &[
                ("task", "t", "title", json!("Tile"), 100 * MIN),
                ("task", "t", "description", json!("a"), 60 * MIN),
                ("task", "t", "priority", json!(1), 57 * MIN),
                ("task", "t", "due", json!("2026-05-12"), 53 * MIN),
                ("task", "t", "priority", json!(3), 40 * MIN),
                ("task", "t", "status", json!("done"), 20 * MIN),
            ],
        )
        .await;
        push(
            &app,
            "Codex",
            &[("task", "t", "title", json!("Tile it"), 56 * MIN)],
        )
        .await;
        app.engine
            .write(Author::server(), |w| {
                w.set(
                    crate::model::Entity::Task,
                    "t",
                    "archived_at",
                    json!(1_800_000_000_000_i64),
                )
            })
            .await
            .unwrap();
        let (updates, plans, since) = app
            .engine
            .db
            .call(|c| Ok((updates(c, 0, i64::MAX)?, replans(c, 0)?, since(c)?)))
            .await
            .unwrap();
        let by: Vec<_> = updates.iter().map(|u| u.agent.as_deref()).collect();
        assert_eq!(by, [None, Some("Codex"), None], "{updates:?}");
        assert!(plans.is_empty());
        assert!(since > 0);
    }
}
