//! `get_context`: everything an agent needs to start, in one call, with Work
//! and Personal (each space) kept apart.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};

use super::names::{Names, priority_name};
use super::tools::{Ctx, ToolResult};
use crate::habits::{self, Filter};
use crate::{interests, timer};

/// Most in-progress tasks shown per space; `in_progress_more` says if there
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

/// The context for what `names` lets the caller see. Each space carries its
/// own projects, labels, habits, interests, work in progress and running
/// timers; `shared` holds what belongs to no one space.
pub fn context(c: &Connection, names: &Names) -> anyhow::Result<Value> {
    let today = habits::server_today();
    let progress = project_progress(c)?;
    let overview = names.overview(&progress);
    let habit_list = habits::list(
        c,
        &Filter {
            spaces: names.space_ids(),
            ..Filter::default()
        },
        today,
    )?;
    let active = interests::list(c, Some("active"))?;
    let timers = running(c)?;
    let notes = open_notes(c)?;
    let topic_areas = topic_areas(c)?;

    let mut spaces = Vec::new();
    for (s, mut out) in names
        .spaces
        .iter()
        .zip(overview["spaces"].as_array().cloned().unwrap_or_default())
    {
        let habits: Vec<Value> = habit_list
            .iter()
            .filter(|h| h["space_id"] == s.id.as_str())
            .map(habit)
            .collect();
        let interests: Vec<Value> = active
            .iter()
            .filter(|i| reaches(i, &s.key))
            .map(interest)
            .collect();
        let (in_progress, more) = in_progress(c, &s.id)?;
        let live = format!(" AND NOT {}", crate::archive::task_sql("tasks"));
        let open: i64 = c.query_row(
            &format!(
                "SELECT count(*) FROM tasks WHERE space_id = ?1 AND deleted = 0 AND kind = 'task'
                   AND status IN ('backlog', 'todo', 'in_progress'){live}"
            ),
            [&s.id],
            |r| r.get(0),
        )?;
        let o = out.as_object_mut().expect("a space is an object");
        for p in o
            .get_mut("topics")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            if let Some(n) = p["id"].as_str().and_then(|id| notes.get(id)) {
                p["open_notes"] = json!(n);
            }
            if let Some(areas) = p["id"].as_str().and_then(|id| topic_areas.get(id)) {
                p["areas"] = json!(areas);
            }
        }
        o.insert("open_tasks".into(), json!(open));
        let no_area: i64 = c.query_row(
            &format!(
                "SELECT count(*) FROM tasks WHERE space_id = ?1 AND deleted = 0 AND kind = 'task'
                   AND {loose}
                   AND status IN ('backlog', 'todo', 'in_progress'){live}",
                loose = crate::areas::task_loose("tasks")
            ),
            [&s.id],
            |r| r.get(0),
        )?;
        o.insert("no_area".into(), json!(no_area));
        let open_notes: i64 = c.query_row(
            &format!(
                "SELECT count(*) FROM tasks WHERE space_id = ?1 AND deleted = 0 AND kind = 'note'
                   AND status NOT IN ('done', 'canceled'){live}"
            ),
            [&s.id],
            |r| r.get(0),
        )?;
        if open_notes > 0 {
            o.insert("open_notes".into(), json!(open_notes));
        }
        o.insert("in_progress".into(), json!(in_progress));
        if more {
            o.insert("in_progress_more".into(), json!(true));
        }
        o.insert("habits".into(), json!(habits));
        o.insert("areas".into(), json!(interests));
        o.insert(
            "this_week".into(),
            week(&crate::capacity::week(c, &s.id, today)?),
        );
        let here: Vec<&Value> = timers
            .iter()
            .filter(|(space_id, _)| space_id == &s.id)
            .map(|(_, entry)| entry)
            .collect();
        if !here.is_empty() {
            o.insert("timers".into(), json!(here));
        }
        spaces.push(out);
    }

    // Interests that reach no space yet; a limited agent sees none of them.
    let loose: Vec<Value> = if names.limited {
        Vec::new()
    } else {
        active
            .iter()
            .filter(|i| i["spaces"].as_array().is_none_or(Vec::is_empty))
            .map(interest)
            .collect()
    };
    Ok(json!({
        "today": today.to_string(),
        "spaces": spaces,
        "shared": { "labels": overview["shared_labels"], "areas": loose },
        "settings": crate::rest::settings::read(c)?,
    }))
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

/// Each live topic's areas by name, the main one first.
fn topic_areas(c: &Connection) -> rusqlite::Result<HashMap<String, Vec<String>>> {
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    let mut stmt = c.prepare_cached(&format!(
        "SELECT p.id, n.name FROM projects p LEFT JOIN json_each({}) a
         LEFT JOIN interests n ON n.id = a.value
         WHERE p.deleted = 0 ORDER BY p.id, a.key",
        crate::areas::topic_all("p")
    ))?;
    let rows = stmt.query_map([], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
    })?;
    for row in rows {
        let (id, area) = row?;
        out.entry(id).or_default().extend(area);
    }
    Ok(out)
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

fn reaches(i: &Value, key: &str) -> bool {
    i["spaces"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|k| k.as_str() == Some(key))
}

/// A habit, short: what today wants.
fn habit(h: &Value) -> Value {
    let s = &h["stats"];
    json!({
        "id": h["id"],
        "name": h["name"],
        "schedule": h["schedule"],
        "target": h["target"],
        "minutes": h["minutes"],
        "week_done": s["week_done"],
        "today": { "due": s["today"]["due"], "done": s["today"]["done"], "count": s["today"]["count"] },
    })
}

/// A space's week, short: what an agent needs before adding work.
fn week(w: &Value) -> Value {
    json!({
        "week_minutes": w["week_minutes"],
        "planned_minutes": w["planned_minutes"],
        "tracked_minutes": w["tracked_minutes"],
        "left_minutes": w["left_minutes"],
        "over_minutes": w["over_minutes"],
        "factor": w["factor"],
        "unestimated_tasks": w["unestimated_tasks"],
    })
}

/// An active interest, short.
fn interest(i: &Value) -> Value {
    let next = &i["next_task"];
    json!({
        "id": i["id"],
        "name": i["name"],
        "next_step": match (next["identifier"].as_str(), next["title"].as_str()) {
            (Some(id), Some(t)) => json!(format!("{id} {t}")),
            (None, Some(t)) => json!(t),
            _ => Value::Null,
        },
        "open_tasks": i["counts"]["open_tasks"],
        "open_notes": i["counts"]["open_notes"],
        "budget": i["budget_by_key"],
        "minutes_this_week": i["time"]["week_ms"].as_i64().unwrap_or(0) / 60_000,
    })
}

/// A space's tasks in progress, most urgent first.
fn in_progress(c: &Connection, space_id: &str) -> rusqlite::Result<(Vec<Value>, bool)> {
    let mut stmt = c.prepare_cached(&format!(
        "SELECT s.key, t.number, t.title, t.priority, t.due FROM tasks t
         JOIN spaces s ON s.id = t.space_id
         WHERE t.space_id = ?1 AND t.deleted = 0 AND t.kind = 'task' AND t.status = 'in_progress'
           AND NOT {}
         ORDER BY CASE t.priority WHEN 0 THEN 5 ELSE t.priority END, t.position, t.created_at
         LIMIT ?2",
        crate::archive::task_sql("t")
    ))?;
    let mut rows: Vec<Value> = stmt
        .query_map(rusqlite::params![space_id, IN_PROGRESS_SHOWN + 1], |r| {
            let key: String = r.get(0)?;
            let number: i64 = r.get(1)?;
            Ok(json!({
                "id": format!("{key}-{number}"),
                "title": r.get::<_, String>(2)?,
                "priority": priority_name(r.get(3)?),
                "due": r.get::<_, Option<String>>(4)?,
            }))
        })?
        .collect::<Result<_, _>>()?;
    let more = rows.len() > IN_PROGRESS_SHOWN;
    rows.truncate(IN_PROGRESS_SHOWN);
    Ok((rows, more))
}

/// The running timers, newest first, each with its task's space.
fn running(c: &Connection) -> rusqlite::Result<Vec<(String, Value)>> {
    let mut out = Vec::new();
    for e in timer::running_all(c)? {
        let Some(task_id) = e["task_id"].as_str() else {
            continue;
        };
        let space: Option<String> = c
            .query_row("SELECT space_id FROM tasks WHERE id = ?1", [task_id], |r| {
                r.get(0)
            })
            .optional()?
            .flatten();
        let minutes = e["duration_ms"].as_i64().unwrap_or_default() / 60_000;
        if let Some(s) = space {
            let entry = json!({ "task": e["task"], "title": e["task_title"], "minutes": minutes });
            out.push((s, entry));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{seed, tool};
    use crate::testutil::TestApp;
    use serde_json::json;

    #[tokio::test]
    async fn keeps_each_space_apart() {
        let app = TestApp::new().await;
        seed(&app).await;
        tool(
            &app,
            "update_task",
            json!({"id": "WRK-1", "status": "in_progress", "estimate": "2h"}),
        )
        .await;
        tool(
            &app,
            "create_habit",
            json!({"space": "PER", "name": "Walk"}),
        )
        .await;
        tool(
            &app,
            "create_area",
            json!({"name": "Kernels", "state": "active"}),
        )
        .await;
        tool(
            &app,
            "create_area",
            json!({"name": "Pickleball", "state": "active"}),
        )
        .await;
        tool(
            &app,
            "update_topic",
            json!({"topic": "Launch", "areas": ["Kernels"]}),
        )
        .await;
        tool(&app, "start_timer", json!({"id": "WRK-1"})).await;
        tool(&app, "start_timer", json!({"id": "PER-1"})).await;

        let out = tool(&app, "get_context", json!({})).await;
        let (work, personal) = (&out["spaces"][0], &out["spaces"][1]);
        assert_eq!(work["key"], "WRK");
        assert_eq!(work["topics"][0]["name"], "Launch");
        assert_eq!(work["topics"][0]["areas"], json!(["Kernels"]));
        assert_eq!(work["no_area"], 0, "WRK-1 is in Launch");
        assert_eq!(work["labels"], json!(["bug"]));
        assert_eq!(work["open_tasks"], 1);
        assert_eq!(work["in_progress"][0]["id"], "WRK-1");
        assert_eq!(work["in_progress"][0]["priority"], "urgent");
        assert_eq!(work["areas"][0]["name"], "Kernels");
        assert_eq!(work["timers"][0]["task"], "WRK-1");
        assert_eq!(work["timers"].as_array().map(Vec::len), Some(1));
        assert_eq!(work["habits"], json!([]));

        assert_eq!(personal["key"], "PER");
        assert_eq!(personal["open_tasks"], 1);
        assert_eq!(personal["no_area"], 1);
        assert_eq!(personal["habits"][0]["name"], "Walk");
        assert_eq!(personal["habits"][0]["today"]["done"], false);
        assert_eq!(personal["areas"], json!([]));
        assert_eq!(personal["timers"][0]["task"], "PER-1");

        assert_eq!(out["shared"]["labels"], json!(["errand"]));
        assert_eq!(
            out["settings"],
            json!({"evening_at": null, "week_start": null, "archive_after_days": null, "open_in": null, "topic_view": null, "area_view": null, "theme_color": null, "expand_subtasks": false})
        );
        assert_eq!(out["shared"]["areas"][0]["name"], "Pickleball");
        assert!(out["today"].as_str().is_some());
    }

    #[tokio::test]
    async fn list_spaces_still_answers_but_is_not_offered() {
        let app = TestApp::new().await;
        let r = crate::mcp::test::call(&app, "tools/list", json!({})).await;
        let names: Vec<&str> = r["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(names[0], "get_context");
        assert!(!names.contains(&"list_spaces"));
        seed(&app).await;
        assert_eq!(
            tool(&app, "list_spaces", json!({})).await["spaces"][0]["key"],
            "WRK"
        );
    }
}
