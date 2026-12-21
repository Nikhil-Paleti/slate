//! Time tracking: time entries on tasks, totals, and the timers that run.
//! Shared by the REST API and the MCP tools. Several tasks can be timed at
//! once, one timer each; each gets its full time, so their sum can be more
//! than the hours that passed.
//!
//! An entry runs while it has a start and no end. Durations of running
//! entries count up to now, so totals move while a timer runs.

use jiff::civil::Date;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::{Value, json};

use crate::engine::LocalWriter;
use crate::model::{Entity, Reject};

/// Now in Unix ms, in SQL.
pub const NOW_MS: &str = "CAST(unixepoch('subsec') * 1000 AS INTEGER)";

/// Entries that count: not deleted and started.
pub const LIVE: &str = "e.deleted = 0 AND e.started_at IS NOT NULL";

/// One entry's length in ms, counting a running one up to now.
pub fn duration_sql() -> String {
    format!("max(0, coalesce(e.ended_at, {NOW_MS}) - e.started_at)")
}

/// Time on one task's own entries, given the task's id column.
pub fn own_sql(task_col: &str) -> String {
    format!(
        "(SELECT coalesce(sum({}), 0) FROM timeentries e WHERE e.task_id = {task_col} AND {LIVE})",
        duration_sql()
    )
}

/// Time on a task's live subtasks, given the task's id column.
pub fn children_sql(task_col: &str) -> String {
    format!(
        "(SELECT coalesce(sum({}), 0) FROM timeentries e JOIN tasks c ON c.id = e.task_id
          WHERE c.parent_id = {task_col} AND c.deleted = 0 AND {LIVE})",
        duration_sql()
    )
}

/// Whether a task has a running timer, given the task's id column.
pub fn running_sql(task_col: &str) -> String {
    format!(
        "EXISTS (SELECT 1 FROM timeentries e WHERE e.task_id = {task_col} AND {LIVE} AND e.ended_at IS NULL)"
    )
}

/// Time on a project's live tasks (subtasks carry the project too).
pub fn project_sql(project_col: &str) -> String {
    format!(
        "(SELECT coalesce(sum({}), 0) FROM timeentries e JOIN tasks pi ON pi.id = e.task_id
          WHERE pi.project_id = {project_col} AND pi.deleted = 0 AND {LIVE})",
        duration_sql()
    )
}

fn select() -> String {
    format!(
        "SELECT e.id, e.task_id, s.key, i.number, i.title, e.started_at, e.ended_at,
                e.note, e.created_at, e.updated_at, {}, e.agent
         FROM timeentries e
         LEFT JOIN tasks i ON i.id = e.task_id
         LEFT JOIN spaces s ON s.id = i.space_id
         WHERE {LIVE}",
        duration_sql()
    )
}

pub fn to_json(r: &Row<'_>) -> rusqlite::Result<Value> {
    let key: Option<String> = r.get(2)?;
    let number: Option<i64> = r.get(3)?;
    let ended: Option<i64> = r.get(6)?;
    Ok(json!({
        "id": r.get::<_, String>(0)?,
        "task_id": r.get::<_, Option<String>>(1)?,
        "task": match (key, number) {
            (Some(k), Some(n)) if !k.is_empty() => Some(format!("{k}-{n}")),
            _ => None,
        },
        "task_title": r.get::<_, Option<String>>(4)?,
        "started_at": r.get::<_, i64>(5)?,
        "ended_at": ended,
        "running": ended.is_none(),
        "duration_ms": r.get::<_, i64>(10)?,
        "note": r.get::<_, String>(7)?,
        // The agent that started or logged it; null when the owner did.
        "agent": r.get::<_, Option<String>>("agent")?,
        "created_at": r.get::<_, i64>(8)?,
        "updated_at": r.get::<_, i64>(9)?,
    }))
}

/// One entry by id, unless it's deleted.
pub fn read(c: &Connection, id: &str) -> rusqlite::Result<Option<Value>> {
    c.query_row(&format!("{} AND e.id = ?1", select()), [id], to_json)
        .optional()
}

/// A task's own entries, newest first.
pub fn entries(c: &Connection, task_id: &str) -> rusqlite::Result<Vec<Value>> {
    let mut stmt = c.prepare_cached(&format!(
        "{} AND e.task_id = ?1 ORDER BY e.started_at DESC, e.id DESC",
        select()
    ))?;
    stmt.query_map([task_id], to_json)?.collect()
}

/// The timer started last, if one runs.
pub fn running(c: &Connection) -> rusqlite::Result<Option<Value>> {
    Ok(running_all(c)?.into_iter().next())
}

/// Every running timer, the one started last first.
pub fn running_all(c: &Connection) -> rusqlite::Result<Vec<Value>> {
    let mut stmt = c.prepare_cached(&format!(
        "{} AND e.ended_at IS NULL ORDER BY e.started_at DESC, e.id DESC",
        select()
    ))?;
    stmt.query_map([], to_json)?.collect()
}

/// Entries that overlap `[from, to)` (Unix ms), oldest first, and the time
/// inside that window. `spaces` limits them to tasks in those spaces.
pub fn report(
    c: &Connection,
    from: i64,
    to: i64,
    task: Option<&str>,
    spaces: Option<&[String]>,
) -> rusqlite::Result<(Vec<Value>, i64)> {
    let mut args: Vec<rusqlite::types::Value> = vec![from.into(), to.into()];
    let mut where_ = format!(" AND e.started_at < ?2 AND coalesce(e.ended_at, {NOW_MS}) > ?1");
    if let Some(task) = task {
        args.push(task.to_owned().into());
        where_.push_str(&format!(" AND e.task_id = ?{}", args.len()));
    }
    if let Some(spaces) = spaces {
        where_.push_str(" AND i.space_id IN (''");
        for s in spaces {
            args.push(s.clone().into());
            where_.push_str(&format!(",?{}", args.len()));
        }
        where_.push(')');
    }
    let sql = format!(
        "SELECT e.id, e.task_id, s.key, i.number, i.title, e.started_at, e.ended_at,
                e.note, e.created_at, e.updated_at, {dur},
                max(0, min(coalesce(e.ended_at, {NOW_MS}), ?2) - max(e.started_at, ?1)), e.agent
         FROM timeentries e
         LEFT JOIN tasks i ON i.id = e.task_id
         LEFT JOIN spaces s ON s.id = i.space_id
         WHERE {LIVE}{where_}
         ORDER BY e.started_at, e.id",
        dur = duration_sql()
    );
    let mut stmt = c.prepare(&sql)?;
    let mut total = 0;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(args), |r| {
            let mut v = to_json(r)?;
            let inside: i64 = r.get(11)?;
            v["in_range_ms"] = json!(inside);
            Ok((v, inside))
        })?
        .map(|r| {
            r.map(|(v, inside)| {
                total += inside;
                v
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((rows, total))
}

/// The clock time inside `[from, to)` that report entries cover: where
/// timers overlap, the stretch counts once. Each entry's total counts it
/// in full, so this is at most their sum.
pub fn clock_ms(entries: &[Value], from: i64, to: i64) -> i64 {
    let mut spans: Vec<(i64, i64)> = entries
        .iter()
        .filter_map(|e| {
            let start = e["started_at"].as_i64()?;
            let end = start + e["duration_ms"].as_i64()?;
            Some((start.max(from), end.min(to)))
        })
        .filter(|(a, b)| a < b)
        .collect();
    spans.sort_unstable();
    let mut total = 0;
    let mut reach = i64::MIN;
    for (a, b) in spans {
        let a = a.max(reach);
        if b > a {
            total += b - a;
            reach = b;
        }
    }
    total
}

/// Starts a timer on a task at `now`, beside any that run. With `switch`,
/// stops the others first. A task already timed keeps its running entry
/// rather than starting a second. Returns the running entry's id and the
/// ids it stopped.
pub fn start(
    w: &mut LocalWriter<'_>,
    task_id: &str,
    now: i64,
    note: &str,
    switch: bool,
) -> anyhow::Result<(String, Vec<String>)> {
    let others = if switch {
        stop_where(w, now, "e.task_id IS NOT ?1", Some(task_id))?
    } else {
        Vec::new()
    };
    let current: Option<String> = w
        .tx()
        .prepare_cached(&format!(
            "SELECT e.id FROM timeentries e
             WHERE {LIVE} AND e.ended_at IS NULL AND e.task_id = ?1
             ORDER BY e.started_at, e.id LIMIT 1"
        ))?
        .query_row([task_id], |r| r.get(0))
        .optional()?;
    if let Some(id) = current {
        return Ok((id, others));
    }
    let id = uuid::Uuid::now_v7().to_string();
    w.set(Entity::TimeEntry, &id, "task_id", json!(task_id))?;
    w.set(Entity::TimeEntry, &id, "note", json!(note))?;
    w.set(Entity::TimeEntry, &id, "deleted", json!(false))?;
    w.set(Entity::TimeEntry, &id, "started_at", json!(now))?;
    Ok((id, others))
}

/// Stops every running timer at `now` (or at its start, if that's later).
/// Returns the ids it stopped.
pub fn stop(w: &mut LocalWriter<'_>, now: i64) -> anyhow::Result<Vec<String>> {
    stop_where(w, now, "1", None)
}

/// Stops one task's timer at `now`, leaving the others running. Returns
/// the ids it stopped: none when the task wasn't timed.
pub fn stop_task(w: &mut LocalWriter<'_>, task_id: &str, now: i64) -> anyhow::Result<Vec<String>> {
    stop_where(w, now, "e.task_id = ?1", Some(task_id))
}

fn stop_where(
    w: &mut LocalWriter<'_>,
    now: i64,
    cond: &str,
    task_id: Option<&str>,
) -> anyhow::Result<Vec<String>> {
    let args: Vec<&str> = task_id.into_iter().collect();
    let running: Vec<(String, i64)> = w
        .tx()
        .prepare_cached(&format!(
            "SELECT e.id, e.started_at FROM timeentries e
             WHERE {LIVE} AND e.ended_at IS NULL AND {cond}"
        ))?
        .query_map(rusqlite::params_from_iter(args), |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?
        .collect::<Result<_, _>>()?;
    for (id, started) in &running {
        w.set(Entity::TimeEntry, id, "ended_at", json!(now.max(*started)))?;
    }
    Ok(running.into_iter().map(|(id, _)| id).collect())
}

/// The timer follows a task's status change from `was` to `status`:
/// moving to In progress starts its timer beside any others, and Done or
/// Canceled stops its timer if it runs. Other moves leave timers alone, and
/// a note never takes a timer.
/// Returns whether it started or stopped one.
pub fn follow_status(
    w: &mut LocalWriter<'_>,
    task_id: &str,
    was: &str,
    status: &str,
    now: i64,
) -> anyhow::Result<bool> {
    if was == status {
        return Ok(false);
    }
    let note: bool = w
        .tx()
        .prepare_cached("SELECT EXISTS (SELECT 1 FROM tasks WHERE id = ?1 AND kind = 'note')")?
        .query_row([task_id], |r| r.get(0))?;
    if note {
        return Ok(false);
    }
    let timed: bool = w
        .tx()
        .prepare_cached(&format!(
            "SELECT {} FROM tasks WHERE id = ?1",
            running_sql("tasks.id")
        ))?
        .query_row([task_id], |r| r.get(0))
        .optional()?
        .unwrap_or(false);
    match status {
        // Already timed: keep the entry that runs rather than split it.
        "in_progress" if !timed => start(w, task_id, now, "", false).map(|_| true),
        "done" | "canceled" if timed => stop_task(w, task_id, now).map(|_| true),
        _ => Ok(false),
    }
}

/// How far ahead of the server's clock a start or end may be.
pub const SLACK_MS: i64 = 5 * 60 * 1000;

/// Turns away a start after its end, or a time too far in the future.
pub fn check_span(started: i64, ended: Option<i64>, now: i64) -> Result<(), Reject> {
    let bad = |m: &str| Err(Reject::new("invalid_time", m));
    if started > now + SLACK_MS {
        return bad("started_at is in the future");
    }
    match ended {
        Some(e) if e < started => bad("ended_at is before started_at"),
        Some(e) if e > now + SLACK_MS => bad("ended_at is in the future"),
        _ => Ok(()),
    }
}

/// An entry's start and end, for checking an edit against.
pub fn span(c: &Connection, id: &str) -> rusqlite::Result<Option<(Option<i64>, Option<i64>)>> {
    c.query_row(
        "SELECT started_at, ended_at FROM timeentries WHERE id = ?1 AND deleted = 0",
        params![id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
}

/// The Unix ms span of slate days `from` to `to`, both included. A day runs
/// from 4 AM to 4 AM in the server's time zone, like habits.
/// Most days one time report covers.
pub const MAX_REPORT_DAYS: i64 = 400;

/// Whether `from..=to` is longer than one report may cover.
pub fn too_long(from: Date, to: Date) -> bool {
    i64::from((to - from).get_days()) >= MAX_REPORT_DAYS
}

pub fn days_ms(from: Date, to: Date) -> anyhow::Result<(i64, i64)> {
    let zone = crate::habits::server_zone();
    let at = |d: Date| -> anyhow::Result<i64> {
        let t = d.at(crate::habits::DAY_ENDS_HOUR as i8, 0, 0, 0);
        let t = zone.to_ambiguous_zoned_datetime(t).compatible()?;
        Ok(t.timestamp().as_millisecond())
    };
    let end = to.checked_add(jiff::Span::new().days(1))?;
    Ok((at(from)?, at(end)?))
}

/// Now in Unix ms.
pub fn now_ms() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

#[cfg(test)]
mod tests {
    use super::clock_ms;
    use serde_json::json;

    #[test]
    fn overlapping_timers_count_once_on_the_clock() {
        let e = |start: i64, ms: i64| json!({"started_at": start, "duration_ms": ms});
        // 0-60 and 30-90 overlap; 100-110 apart; 200-260 is cut at 240.
        let entries = [e(0, 60), e(30, 60), e(100, 10), e(200, 60), e(40, 10)];
        assert_eq!(clock_ms(&entries, 0, 240), 90 + 10 + 40);
        assert_eq!(clock_ms(&entries, 50, 105), 40 + 5);
        assert_eq!(clock_ms(&[], 0, 10), 0);
    }
}
