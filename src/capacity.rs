//! Capacity: what a space's week holds against the hours he gave it.
//!
//! Every number here comes from his settings and his history; nothing has a
//! default. A space with no weekly hours still gets its planned and tracked
//! time, just no "left" or "over".
//!
//! Planned time for a week is:
//! - tasks set for the week (Do on inside it) or in progress: each one's
//!   estimate times his accuracy factor, less time already on it before
//!   the week started;
//! - habits with minutes: sessions the schedule asks for times the daily
//!   target times the minutes;
//! - active interests with a budget in the space: whatever of the budget
//!   their own tasks and habits above don't already fill.
//!
//! The accuracy factor is the median of tracked time over estimate for the
//! space's last 20 done tasks that have both, and 1 until there are 5.

use std::collections::HashMap;

use jiff::civil::Date;
use rusqlite::{Connection, params};
use serde_json::{Value, json};

use crate::habits::{Schedule, week_start};
use crate::timer::{self, LIVE};

/// Done tasks the factor looks back over.
const FACTOR_TASKS: usize = 20;
/// Done tasks needed before the factor moves off 1.
const FACTOR_MIN: usize = 5;

/// The median of tracked over estimated for the space's recent done tasks,
/// and how many tasks it came from. 1 until there are enough.
pub fn factor(c: &Connection, space_id: &str) -> rusqlite::Result<(f64, usize)> {
    let mut ratios: Vec<f64> = c
        .prepare_cached(&format!(
            "SELECT t.estimate, {own} AS tracked FROM tasks t
             WHERE t.space_id = ?1 AND t.deleted = 0 AND t.kind = 'task' AND t.status = 'done'
               AND t.estimate IS NOT NULL AND tracked > 0
             ORDER BY t.completed_at DESC LIMIT {FACTOR_TASKS}",
            own = timer::own_sql("t.id")
        ))?
        .query_map([space_id], |r| {
            let est: i64 = r.get(0)?;
            let ms: i64 = r.get(1)?;
            Ok(ms as f64 / 60_000.0 / est as f64)
        })?
        .collect::<Result<_, _>>()?;
    let n = ratios.len();
    if n < FACTOR_MIN {
        return Ok((1.0, n));
    }
    ratios.sort_by(f64::total_cmp);
    let mid = n / 2;
    let median = if n % 2 == 0 {
        (ratios[mid - 1] + ratios[mid]) / 2.0
    } else {
        ratios[mid]
    };
    Ok(((median * 100.0).round() / 100.0, n))
}

/// Sessions a schedule asks for in a whole week.
fn sessions(s: &Schedule) -> i64 {
    match s {
        Schedule::EveryDay => 7,
        Schedule::Days(d) => d.len() as i64,
        Schedule::PerWeek(n) => *n,
    }
}

/// The week from Monday `start` for one space, as minutes.
pub fn week(c: &Connection, space_id: &str, today: Date) -> anyhow::Result<Value> {
    let start = week_start(today);
    let end = start.checked_add(jiff::Span::new().days(6))?;
    let (from_ms, to_ms) = timer::days_ms(start, end)?;
    let weekly: Option<i64> = c.query_row(
        "SELECT weekly_min FROM spaces WHERE id = ?1",
        [space_id],
        |r| r.get(0),
    )?;
    let (f, samples) = factor(c, space_id)?;

    // Per interest: what its own tasks and habits already plan. A task in a
    // project counts for its project's interest (src/interests.rs).
    let mut by_interest: HashMap<String, i64> = HashMap::new();

    let mut tasks_min = 0;
    let mut unestimated = 0;
    let mut stmt = c.prepare_cached(&format!(
        "SELECT t.estimate, {interest},
                (SELECT coalesce(sum({dur}), 0) FROM timeentries e
                 WHERE e.task_id = t.id AND {LIVE} AND e.started_at < ?2)
         FROM tasks t LEFT JOIN projects p ON p.id = t.project_id AND p.deleted = 0
         WHERE t.space_id = ?1 AND t.deleted = 0 AND t.kind = 'task'
           AND (t.status = 'in_progress'
                OR (t.status IN ('backlog', 'todo') AND t.do_on BETWEEN ?3 AND ?4))",
        dur = timer::duration_sql(),
        interest = crate::interests::TASK_INTEREST,
    ))?;
    let rows = stmt.query_map(
        params![space_id, from_ms, start.to_string(), end.to_string()],
        |r| {
            Ok((
                r.get::<_, Option<i64>>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, i64>(2)?,
            ))
        },
    )?;
    for row in rows {
        let (estimate, interest, before_ms) = row?;
        let Some(est) = estimate else {
            unestimated += 1;
            continue;
        };
        let left = ((est as f64 * f).round() as i64 - before_ms / 60_000).max(0);
        tasks_min += left;
        if let Some(i) = interest {
            *by_interest.entry(i).or_default() += left;
        }
    }

    let mut habits_min = 0;
    let mut habits_unset = 0;
    let mut stmt = c.prepare_cached(
        "SELECT schedule, target, minutes, interest_id FROM habits
         WHERE space_id = ?1 AND deleted = 0 AND archived = 0
           AND (starts IS NULL OR starts <= ?2)",
    )?;
    let rows = stmt.query_map(params![space_id, end.to_string()], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, Option<i64>>(2)?,
            r.get::<_, Option<String>>(3)?,
        ))
    })?;
    for row in rows {
        let (schedule, target, minutes, interest) = row?;
        let Some(minutes) = minutes else {
            habits_unset += 1;
            continue;
        };
        let schedule = serde_json::from_str(&schedule)
            .ok()
            .and_then(|v| Schedule::parse(&v))
            .unwrap_or(Schedule::EveryDay);
        let m = sessions(&schedule) * target * minutes;
        habits_min += m;
        if let Some(i) = interest {
            *by_interest.entry(i).or_default() += m;
        }
    }

    let mut interests_min = 0;
    let mut stmt = c.prepare_cached(
        "SELECT id, budget FROM interests
         WHERE deleted = 0 AND state = 'active' AND budget IS NOT NULL",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    for row in rows {
        let (id, budget) = row?;
        let budget: Value = serde_json::from_str(&budget).unwrap_or(Value::Null);
        if let Some(m) = budget[space_id].as_i64() {
            interests_min += (m - by_interest.get(&id).copied().unwrap_or(0)).max(0);
        }
    }

    let (_, tracked_ms) = timer::report(c, from_ms, to_ms, None, Some(&[space_id.to_owned()]))?;
    let planned = tasks_min + habits_min + interests_min;
    Ok(json!({
        "week_start": start.to_string(),
        "week_minutes": weekly,
        "planned_minutes": planned,
        "tasks_minutes": tasks_min,
        "habits_minutes": habits_min,
        "interests_minutes": interests_min,
        "tracked_minutes": tracked_ms / 60_000,
        "left_minutes": weekly.map(|w| (w - planned).max(0)),
        "over_minutes": weekly.map(|w| (planned - w).max(0)),
        "factor": f,
        "factor_from_tasks": samples,
        "unestimated_tasks": unestimated,
        "habits_without_minutes": habits_unset,
    }))
}

#[cfg(test)]
mod tests {
    use crate::testutil::TestApp;
    use axum::http::{Method, StatusCode};
    use serde_json::{Value, json};

    const MIN: i64 = 60_000;

    async fn made(app: &TestApp, uri: &str, body: Value) {
        let (status, out) = app.post(uri, body).await;
        assert_eq!(status, StatusCode::CREATED, "{out}");
    }

    async fn week(app: &TestApp) -> Value {
        let (status, out) = app.get("/api/spaces/w/week?today=2026-12-09").await;
        assert_eq!(status, StatusCode::OK, "{out}");
        out
    }

    #[tokio::test]
    async fn a_week_adds_tasks_habits_and_interests() {
        let app = TestApp::new().await;
        made(
            &app,
            "/api/spaces",
            json!({"id": "w", "name": "Work", "key": "WRK"}),
        )
        .await;

        let out = week(&app).await;
        assert_eq!(out["week_start"], "2026-12-07", "a Monday");
        assert!(out["week_minutes"].is_null(), "no hours set");
        assert!(out["left_minutes"].is_null() && out["over_minutes"].is_null());
        assert_eq!(out["planned_minutes"], 0);
        assert_eq!(out["factor"], 1.0);

        // Set for this week, in progress, next week, and no estimate.
        for (id, est, status, day) in [
            ("a", json!(120), "todo", json!("2026-12-10")),
            ("b", json!(60), "in_progress", Value::Null),
            ("c", json!(600), "todo", json!("2026-12-15")),
            ("d", Value::Null, "backlog", json!("2026-12-11")),
        ] {
            made(
                &app,
                "/api/tasks",
                json!({"id": id, "space_id": "w", "title": id, "estimate": est,
                       "status": status, "do_on": day}),
            )
            .await;
        }
        // Half an hour on b before the week.
        made(
            &app,
            "/api/tasks/b/time",
            json!({"started_at": 1_764_000_000_000_i64, "ended_at": 1_764_000_000_000_i64 + 30 * MIN}),
        )
        .await;
        // 3 days a week, 45 minutes; and one with no minutes.
        made(
            &app,
            "/api/habits",
            json!({"id": "h", "space_id": "w", "name": "Kernel", "schedule": {"per_week": 3}, "minutes": 45, "starts": "2026-11-01"}),
        )
        .await;
        made(
            &app,
            "/api/habits",
            json!({"id": "h2", "space_id": "w", "name": "Read", "starts": "2026-11-01"}),
        )
        .await;
        // An interest with 4h here, of which habit h fills 2h15.
        made(
            &app,
            "/api/interests",
            json!({"id": "k", "name": "Kernels", "state": "active", "budget": {"w": 240}}),
        )
        .await;
        app.request(
            Method::PATCH,
            "/api/habits/h",
            Some(json!({"interest_id": "k"})),
        )
        .await;

        let out = week(&app).await;
        assert_eq!(out["tasks_minutes"], 120 + 30, "{out}");
        assert_eq!(out["unestimated_tasks"], 1);
        assert_eq!(out["habits_minutes"], 135);
        assert_eq!(out["habits_without_minutes"], 1);
        assert_eq!(out["interests_minutes"], 240 - 135);
        assert_eq!(out["planned_minutes"], 150 + 135 + 105);

        app.request(
            Method::PATCH,
            "/api/spaces/w",
            Some(json!({"weekly_min": 300})),
        )
        .await;
        let out = week(&app).await;
        assert_eq!(out["over_minutes"], 90);
        assert_eq!(out["left_minutes"], 0);
    }

    #[tokio::test]
    async fn a_task_in_a_project_counts_for_the_projects_interest() {
        let app = TestApp::new().await;
        made(
            &app,
            "/api/spaces",
            json!({"id": "w", "name": "Work", "key": "WRK"}),
        )
        .await;
        for (id, name, min) in [("k", "Kernels", 240), ("j", "Japanese", 30)] {
            made(
                &app,
                "/api/interests",
                json!({"id": id, "name": name, "state": "active", "budget": {"w": min}}),
            )
            .await;
        }
        made(
            &app,
            "/api/projects",
            json!({"id": "flash", "space_id": "w", "name": "Flash attention", "interest_id": "k"}),
        )
        .await;
        // An hour this week, in Kernels' project, with Japanese left on it
        // from before it moved there.
        made(
            &app,
            "/api/tasks",
            json!({"id": "a", "space_id": "w", "title": "Tile the softmax", "project_id": "flash",
                   "estimate": 60, "status": "todo", "do_on": "2026-12-10"}),
        )
        .await;
        app.request(
            Method::PATCH,
            "/api/tasks/a",
            Some(json!({"interest_id": "j"})),
        )
        .await;

        let out = week(&app).await;
        assert_eq!(out["tasks_minutes"], 60);
        assert_eq!(out["interests_minutes"], (240 - 60) + 30, "{out}");
    }

    #[tokio::test]
    async fn the_factor_is_the_median_after_five_tasks() {
        let app = TestApp::new().await;
        made(
            &app,
            "/api/spaces",
            json!({"id": "w", "name": "Work", "key": "WRK"}),
        )
        .await;
        // Took 1.0, 1.5, 2.0, 2.0 and 3.0 times the estimate.
        for (i, took) in [60, 90, 120, 120, 180].into_iter().enumerate() {
            let id = format!("t{i}");
            made(
                &app,
                "/api/tasks",
                json!({"id": id, "space_id": "w", "title": id, "estimate": 60, "status": "todo"}),
            )
            .await;
            let start = 1_764_000_000_000_i64 + i as i64 * 1_000 * MIN;
            made(
                &app,
                &format!("/api/tasks/{id}/time"),
                json!({"started_at": start, "ended_at": start + took * MIN}),
            )
            .await;
            if i < 4 {
                app.request(
                    Method::PATCH,
                    &format!("/api/tasks/{id}"),
                    Some(json!({"status": "done"})),
                )
                .await;
            }
        }
        assert_eq!(week(&app).await["factor"], 1.0, "four aren't enough");
        app.request(
            Method::PATCH,
            "/api/tasks/t4",
            Some(json!({"status": "done"})),
        )
        .await;
        let out = week(&app).await;
        assert_eq!(out["factor"], 2.0);
        assert_eq!(out["factor_from_tasks"], 5);
    }
}
