//! `get_context`: everything an agent needs to start, in one call.

use std::collections::HashMap;

use rusqlite::Connection;
use serde_json::{Value, json};

use super::names::{Names, priority_name};
use super::tools::{Ctx, ToolResult};
use crate::habits::{self, Filter};
use crate::interests;

/// Most in-progress tasks shown; `in_progress_more` says if there
/// were more.
const IN_PROGRESS_SHOWN: usize = 20;

pub fn get_context_schema() -> Value {
    json!({ "type": "object", "properties": {}, "additionalProperties": false })
}

/// `get_context`.
pub async fn get_context(ctx: &Ctx<'_>) -> ToolResult {
    let only = ctx.spaces.clone();
    let out = ctx
        .engine
        .db
        .call(move |c| {
            let names = Names::load(c, only.as_deref())?;
            context(c, &names)
        })
        .await?;
    Ok(out)
}

/// The context for what `names` lets the caller see.
pub fn context(c: &Connection, names: &Names) -> anyhow::Result<Value> {
    let today = habits::server_today();
    let only = names.only().map(|o| json!(o).to_string());
    // Live tasks the caller may see, as `t`.
    let mine = format!(
        "FROM tasks t WHERE t.deleted = 0 AND (?1 IS NULL OR {}) AND NOT {}",
        crate::areas::task_in_any("t", "?1"),
        crate::archive::task_sql("t")
    );
    let count = |what: &str| -> rusqlite::Result<i64> {
        c.query_row(
            &format!("SELECT count(*) {mine} AND {what}"),
            [&only],
            |r| r.get(0),
        )
    };
    let open = "t.kind = 'task' AND t.status IN ('backlog', 'todo', 'in_progress')";

    let progress = project_progress(c)?;
    let notes = open_notes(c)?;
    let topic_areas = topic_areas(c)?;
    let topics: Vec<Value> = names
        .projects
        .iter()
        .filter(|p| !p.archived)
        .map(|p| {
            let (done, total, status) = progress.get(&p.id).cloned().unwrap_or_default();
            let areas = topic_areas.get(&p.id).cloned().unwrap_or_default();
            let mut v = json!({ "id": p.id, "name": p.name, "status": status,
                                "areas": names.area_names(&json!(areas)),
                                "done": done, "total": total });
            if let Some(n) = notes.get(&p.id) {
                v["open_notes"] = json!(n);
            }
            v
        })
        .collect();
    let areas: Vec<Value> = interests::list(c, Some("active"))?
        .iter()
        .filter(|i| {
            i["id"]
                .as_str()
                .is_some_and(|id| names.area_name(id).is_some())
        })
        .map(interest)
        .collect();
    let habits: Vec<Value> = habits::list(
        c,
        &Filter {
            only: names.only(),
            ..Filter::default()
        },
        today,
    )?
    .iter()
    .map(|h| habit(names, h))
    .collect();
    let labels: Vec<&str> = names.labels.iter().map(|l| l.name.as_str()).collect();
    let (in_progress, more) = in_progress(c, &mine, &only)?;
    let mut out = json!({
        "today": today.to_string(),
        "areas": areas,
        "topics": topics,
        "labels": labels,
        "habits": habits,
        "open_tasks": count(open)?,
        "no_area": count(&format!("{open} AND {}", crate::areas::task_loose("t")))?,
        "open_notes": count("t.kind = 'note' AND t.status NOT IN ('done', 'canceled')")?,
        "in_progress": in_progress,
        "settings": crate::rest::settings::read(c)?,
    });
    if more {
        out["in_progress_more"] = json!(true);
    }
    Ok(out)
}

/// Each project's done and live task counts, and its status.
pub fn project_progress(c: &Connection) -> rusqlite::Result<HashMap<String, (i64, i64, String)>> {
    let mut stmt = c.prepare_cached(
        "SELECT p.id, p.status,
                count(i.id) FILTER (WHERE i.status = 'done'),
                count(i.id) FILTER (WHERE i.status != 'canceled')
         FROM projects p
         LEFT JOIN tasks i ON i.project_id = p.id AND i.deleted = 0 AND i.kind = 'task'
         WHERE p.deleted = 0 GROUP BY p.id",
    )?;
    stmt.query_map([], |r| Ok((r.get(0)?, (r.get(2)?, r.get(3)?, r.get(1)?))))?
        .collect()
}

/// Each live topic's areas by id, the main one first.
fn topic_areas(c: &Connection) -> rusqlite::Result<HashMap<String, Vec<String>>> {
    let rows: Vec<(String, String)> = c
        .prepare_cached(&format!(
            "SELECT p.id, {} FROM projects p WHERE p.deleted = 0",
            crate::areas::topic_all("p")
        ))?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    Ok(rows
        .into_iter()
        .map(|(id, areas)| (id, serde_json::from_str(&areas).unwrap_or_default()))
        .collect())
}

/// Each project's open notes, for projects that have any.
fn open_notes(c: &Connection) -> rusqlite::Result<HashMap<String, i64>> {
    c.prepare_cached(&format!(
        "SELECT project_id, count(*) FROM tasks
         WHERE project_id IS NOT NULL AND deleted = 0 AND kind = 'note'
           AND status NOT IN ('done', 'canceled') AND NOT {}
         GROUP BY project_id",
        crate::archive::task_sql("tasks")
    ))?
    .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
    .collect()
}

/// A habit, short: what today wants.
fn habit(names: &Names, h: &Value) -> Value {
    let s = &h["stats"];
    json!({
        "id": h["id"],
        "name": h["name"],
        "area": h["interest_id"].as_str().and_then(|a| names.area_name(a)),
        "schedule": h["schedule"],
        "target": h["target"],
        "week_done": s["week_done"],
        "today": { "due": s["today"]["due"], "done": s["today"]["done"], "count": s["today"]["count"] },
    })
}

/// An active interest, short.
fn interest(i: &Value) -> Value {
    let next = &i["next_task"];
    json!({
        "id": i["id"],
        "name": i["name"],
        "next_step": match (next["short_id"].as_str(), next["title"].as_str()) {
            (Some(id), Some(t)) => json!(format!("{id} {t}")),
            (None, Some(t)) => json!(t),
            _ => Value::Null,
        },
        "open_tasks": i["counts"]["open_tasks"],
        "open_notes": i["counts"]["open_notes"],
        "minutes_this_week": i["time"]["week_ms"].as_i64().unwrap_or(0) / 60_000,
    })
}

/// Tasks in progress, most urgent first, from the ones `mine` selects.
fn in_progress(
    c: &Connection,
    mine: &str,
    only: &Option<String>,
) -> rusqlite::Result<(Vec<Value>, bool)> {
    let mut stmt = c.prepare_cached(&format!(
        "SELECT t.short_id, t.title, t.priority, t.due {mine}
           AND t.kind = 'task' AND t.status = 'in_progress'
         ORDER BY CASE t.priority WHEN 0 THEN 5 ELSE t.priority END, t.position, t.created_at
         LIMIT ?2"
    ))?;
    let mut rows: Vec<Value> = stmt
        .query_map(rusqlite::params![only, IN_PROGRESS_SHOWN + 1], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "title": r.get::<_, String>(1)?,
                "priority": priority_name(r.get(2)?),
                "due": r.get::<_, Option<String>>(3)?,
            }))
        })?
        .collect::<Result<_, _>>()?;
    let more = rows.len() > IN_PROGRESS_SHOWN;
    rows.truncate(IN_PROGRESS_SHOWN);
    Ok((rows, more))
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{seed, tool};
    use crate::testutil::TestApp;
    use serde_json::json;

    #[tokio::test]
    async fn one_call_has_what_an_agent_needs() {
        let app = TestApp::new().await;
        seed(&app).await;
        tool(
            &app,
            "update_task",
            json!({"id": "00000001", "status": "in_progress", "estimate": "2h"}),
        )
        .await;
        tool(
            &app,
            "create_habit",
            json!({"name": "Walk", "area": "Personal"}),
        )
        .await;
        tool(&app, "create_task", json!({"title": "Loose"})).await;
        tool(
            &app,
            "create_task",
            json!({"title": "Launch checklist", "kind": "note", "topic": "Launch"}),
        )
        .await;

        let out = tool(&app, "get_context", json!({})).await;
        let names: Vec<&str> = out["areas"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["Work", "Personal"]);
        assert_eq!(out["areas"][0]["next_step"], "00000001 Fix login bug");
        assert_eq!(
            out["topics"],
            json!([{"id": "launch", "name": "Launch", "status": "active", "areas": ["Work"],
                    "done": 1, "total": 2, "open_notes": 1}])
        );
        assert_eq!(out["labels"], json!(["bug", "errand"]));
        assert_eq!(out["open_tasks"], 3);
        assert_eq!(out["no_area"], 1);
        assert_eq!(out["open_notes"], 1);
        assert_eq!(out["in_progress"][0]["id"], "00000001");
        assert_eq!(out["in_progress"][0]["priority"], "urgent");
        assert_eq!(out["habits"][0]["name"], "Walk");
        assert_eq!(out["habits"][0]["area"], "Personal");
        assert_eq!(out["habits"][0]["today"]["done"], false);
        assert_eq!(
            out["settings"],
            json!({"evening_at": null, "week_start": null, "archive_after_days": null, "open_in": null, "topic_view": null, "area_view": null, "theme_color": null, "expand_subtasks": false})
        );
        assert!(out["today"].as_str().is_some());
    }
}
