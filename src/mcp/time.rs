//! Time tracking tools: log time after the fact and see where it went.
//! Times are shown in the server's time zone (`SLATE_TIMEZONE`) as
//! `YYYY-MM-DDTHH:MM`, and lengths in minutes, so agents never handle Unix
//! milliseconds.

use jiff::Timestamp;
use jiff::civil::DateTime;
use rusqlite::Connection;
use serde_json::{Value, json};

use super::names::Names;
use super::tools::{Ctx, ToolError, ToolResult};
use super::write::in_write;
use crate::engine::LocalWriter;
use crate::habits::{parse_date, server_today, server_zone};
use crate::model::Entity;
use crate::timer;

/// Most entries a report lists one by one.
const MAX_REPORT_ENTRIES: usize = 200;

/// Longest stretch `log_time` takes: a day.
const MAX_MINUTES: i64 = 24 * 60;

pub fn log_time_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "id": { "type": "string", "description": "The task's short id, e.g. 7k3m9x2q." },
            "minutes": { "type": "integer", "minimum": 1, "maximum": MAX_MINUTES,
                         "description": "How long the work took." },
            "ended": { "type": "string",
                       "description": "When it ended, YYYY-MM-DDTHH:MM in the owner's time zone. Now if left out." },
            "note": { "type": "string" }
        },
        "required": ["id", "minutes"],
        "additionalProperties": false
    })
}

pub fn time_report_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "from": { "type": "string", "description": "First day, YYYY-MM-DD. Today if left out." },
            "to": { "type": "string", "description": "Last day, included. Same as from if left out." },
            "id": { "type": "string", "description": "Only this task (short id)." }
        },
        "additionalProperties": false
    })
}

fn minutes(ms: i64) -> i64 {
    (ms + 30_000) / 60_000
}

pub(super) fn local(ms: i64) -> Value {
    match Timestamp::from_millisecond(ms) {
        Ok(t) => json!(
            server_zone()
                .to_datetime(t)
                .strftime("%Y-%m-%dT%H:%M")
                .to_string()
        ),
        Err(_) => Value::Null,
    }
}

/// A time entry in the agent's shape.
fn entry(e: &Value) -> Value {
    let mut out = json!({
        "task": e["task"].as_str().or(e["task_id"].as_str()),
        "title": e["task_title"],
        "started": local(e["started_at"].as_i64().unwrap_or_default()),
        "minutes": minutes(e["duration_ms"].as_i64().unwrap_or_default()),
    });
    let o = out.as_object_mut().expect("object");
    if let Some(end) = e["ended_at"].as_i64() {
        o.insert("ended".into(), local(end));
    }
    if e["note"].as_str().is_some_and(|n| !n.is_empty()) {
        o.insert("note".into(), e["note"].clone());
    }
    if let Some(agent) = e["agent"].as_str() {
        o.insert("agent".into(), json!(agent));
    }
    out
}

/// The task an agent named, if it may see it: its id.
fn task(c: &Connection, names: &Names, given: &str) -> rusqlite::Result<Result<String, ToolError>> {
    Ok(match names.find_task(c, given)? {
        None => Err(ToolError(format!("no task {given:?}"))),
        Some(i) => Ok(i["id"].as_str().unwrap_or_default().to_owned()),
    })
}

/// Time a step logged, and the task it's on.
pub struct Logged {
    pub task: String,
    entry: String,
}

impl Logged {
    /// The entry, in the agent's shape.
    pub fn view(&self, c: &Connection) -> rusqlite::Result<Value> {
        let e = timer::read(c, &self.entry)?;
        Ok(json!({ "logged": e.as_ref().map(entry) }))
    }
}

/// `log_time`'s work inside a write.
pub fn log_time_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<Logged, ToolError> {
    let given = args["id"].as_str().unwrap_or_default();
    let Some(mins) = args["minutes"]
        .as_i64()
        .filter(|m| (1..=MAX_MINUTES).contains(m))
    else {
        return Err(ToolError(format!(
            "minutes must be a whole number from 1 to {MAX_MINUTES}"
        )));
    };
    let now = timer::now_ms();
    let ended = match &args["ended"] {
        Value::Null => now,
        Value::String(s) => parse_time(s).ok_or_else(|| {
            ToolError("ended must be YYYY-MM-DDTHH:MM in the owner's time zone".into())
        })?,
        _ => return Err(ToolError("ended must be text".into())),
    };
    let started = ended - mins * 60_000;
    timer::check_span(started, Some(ended), now).map_err(|r| ToolError(r.message))?;
    let note = args["note"].as_str().unwrap_or_default().trim().to_owned();
    let id = task(w.tx(), names, given)??;
    let key = w.new_id();
    w.set(Entity::TimeEntry, &key, "task_id", json!(id))?;
    w.set(Entity::TimeEntry, &key, "ended_at", json!(ended))?;
    w.set(Entity::TimeEntry, &key, "note", json!(note))?;
    w.set(Entity::TimeEntry, &key, "deleted", json!(false))?;
    w.set(Entity::TimeEntry, &key, "started_at", json!(started))?;
    Ok(Logged {
        task: id,
        entry: key,
    })
}

/// Reads `YYYY-MM-DDTHH:MM` in the server's zone, or an RFC 3339 time.
fn parse_time(s: &str) -> Option<i64> {
    let s = s.trim();
    if let Ok(t) = s.parse::<Timestamp>() {
        return Some(t.as_millisecond());
    }
    let dt: DateTime = s.replace(' ', "T").parse().ok()?;
    let zoned = server_zone()
        .to_ambiguous_zoned_datetime(dt)
        .compatible()
        .ok()?;
    Some(zoned.timestamp().as_millisecond())
}

/// `log_time`.
pub async fn log_time(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let done = in_write(ctx, move |w, names| log_time_in(w, names, &args)).await?;
    Ok(ctx.engine.db.call(move |c| Ok(done.view(c)?)).await?)
}

/// `time_report`.
pub async fn time_report(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let day = |field: &str| -> Result<Option<jiff::civil::Date>, ToolError> {
        match &args[field] {
            Value::Null => Ok(None),
            Value::String(s) => parse_date(s)
                .map(Some)
                .ok_or_else(|| ToolError(format!("{field} must be YYYY-MM-DD"))),
            _ => Err(ToolError(format!("{field} must be YYYY-MM-DD"))),
        }
    };
    let from = day("from")?.unwrap_or_else(server_today);
    let to = day("to")?.unwrap_or(from);
    if to < from {
        return Err(ToolError("to is before from".into()));
    }
    if timer::too_long(from, to) {
        return Err(ToolError(format!(
            "a report covers at most {} days",
            timer::MAX_REPORT_DAYS
        )));
    }
    let (start, end) = timer::days_ms(from, to).map_err(|e| ToolError(e.to_string()))?;
    let given = args["id"].as_str().map(str::to_owned);
    let only = ctx.spaces.clone();
    let (entries, total, names) = ctx
        .engine
        .db
        .call(move |c| {
            let names = Names::load(c, only.as_deref())?;
            let task_id = match given {
                None => None,
                Some(g) => match task(c, &names, &g)? {
                    Ok(id) => Some(id),
                    Err(e) => return Ok(Err(e)),
                },
            };
            let only = names.only();
            let (entries, total) =
                timer::report(c, start, end, task_id.as_deref(), only.as_deref())?;
            Ok(Ok((entries, total, names)))
        })
        .await??;

    // Time by task, most first, with the part agents logged.
    struct Row {
        id: Value,
        title: Value,
        space: Value,
        ms: i64,
        agents: i64,
    }
    let mut by: Vec<Row> = Vec::new();
    for e in &entries {
        let key = e["task"].clone();
        let ms = e["in_range_ms"].as_i64().unwrap_or_default();
        let agents = if e["agent"].is_string() { ms } else { 0 };
        match by.iter_mut().find(|r| r.id == key) {
            Some(row) => {
                row.ms += ms;
                row.agents += agents;
            }
            None => by.push(Row {
                id: key,
                title: e["task_title"].clone(),
                space: json!(e["space_id"].as_str().and_then(|a| names.space_name(a))),
                ms,
                agents,
            }),
        }
    }
    by.sort_by_key(|r| std::cmp::Reverse(r.ms));
    let agent_ms: i64 = by.iter().map(|r| r.agents).sum();
    let listed: Vec<Value> = entries.iter().take(MAX_REPORT_ENTRIES).map(entry).collect();
    // Time by space, each with its tasks: a task's counts in its main one.
    let mut spaces: Vec<(Value, i64, Vec<Value>)> = Vec::new();
    for r in &by {
        let mut t = json!({ "id": r.id, "title": r.title, "minutes": minutes(r.ms) });
        if r.agents > 0 {
            t["agent_minutes"] = json!(minutes(r.agents));
        }
        match spaces.iter_mut().find(|(a, ..)| *a == r.space) {
            Some((_, ms, tasks)) => {
                *ms += r.ms;
                tasks.push(t);
            }
            None => spaces.push((r.space.clone(), r.ms, vec![t])),
        }
    }
    spaces.sort_by_key(|(_, ms, _)| std::cmp::Reverse(*ms));
    let spaces: Vec<Value> = spaces
        .into_iter()
        .map(|(space, ms, tasks)| json!({ "space": space, "minutes": minutes(ms), "tasks": tasks }))
        .collect();
    let clock = timer::clock_ms(&entries, start, end.min(timer::now_ms()));
    let mut out = json!({
        "from": from.to_string(),
        "to": to.to_string(),
        "total_minutes": minutes(total),
        "your_minutes": minutes(total - agent_ms),
        "agent_minutes": minutes(agent_ms),
        "spaces": spaces,
        "entries": listed,
        "days_end": format!("{}:00", crate::habits::DAY_ENDS_HOUR),
    });
    if clock < total {
        // Entries overlapped: each task got its full time.
        out["clock_minutes"] = json!(minutes(clock));
    }
    if entries.len() > MAX_REPORT_ENTRIES {
        out["more_entries"] = json!(entries.len() - MAX_REPORT_ENTRIES);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{seed, tool, tool_as, tool_error};
    use crate::testutil::TestApp;
    use serde_json::{Value, json};

    #[tokio::test]
    async fn a_remembered_timer_tool_says_what_to_do() {
        let app = TestApp::new().await;
        seed(&app).await;
        for name in ["start_timer", "stop_timer", "get_timer"] {
            let msg = tool_error(&app, name, json!({"id": "00000001"})).await;
            assert!(msg.contains("log_time"), "{name}: {msg}");
        }
        let task = tool(&app, "get_task", json!({"id": "00000001"})).await;
        assert!(task.get("time").is_none(), "nothing was timed: {task}");
    }

    #[tokio::test]
    async fn log_time_and_report() {
        let app = TestApp::new().await;
        seed(&app).await;
        let out = tool(
            &app,
            "log_time",
            json!({"id": "00000001", "minutes": 90, "note": "pairing"}),
        )
        .await;
        assert_eq!(out["logged"]["minutes"], 90);
        assert_eq!(out["logged"]["note"], "pairing");
        tool(&app, "log_time", json!({"id": "00000003", "minutes": 20})).await;
        tool(&app, "log_time", json!({"id": "00000001", "minutes": 10})).await;

        let task = tool(&app, "get_task", json!({"id": "00000001"})).await;
        assert_eq!(task["time"]["minutes"], 100);
        // Logged "now" may fall before today's 4 AM, so report on both days.
        let today = crate::habits::server_today();
        let yesterday = today.yesterday().unwrap();
        let r = tool(
            &app,
            "time_report",
            json!({"from": yesterday.to_string(), "to": today.to_string()}),
        )
        .await;
        assert_eq!(r["total_minutes"], 120);
        assert_eq!(r["spaces"][0]["space"], "Work");
        assert_eq!(r["spaces"][0]["minutes"], 100);
        assert_eq!(
            r["spaces"][0]["tasks"][0],
            json!({"id": "00000001", "title": "Fix login bug", "minutes": 100})
        );
        assert_eq!(r["spaces"][1]["space"], "Personal");
        assert_eq!(r["spaces"][1]["minutes"], 20);
        assert_eq!(r["entries"].as_array().unwrap().len(), 3);
        let r = tool(
            &app,
            "time_report",
            json!({"from": yesterday.to_string(), "to": today.to_string(), "id": "00000003"}),
        )
        .await;
        assert_eq!(r["total_minutes"], 20);

        let msg = tool_error(&app, "log_time", json!({"id": "00000001", "minutes": 0})).await;
        assert!(msg.contains("minutes"), "{msg}");
        let msg = tool_error(
            &app,
            "log_time",
            json!({"id": "00000001", "minutes": 5, "ended": "2099-01-01T10:00"}),
        )
        .await;
        assert!(msg.contains("future"), "{msg}");
        let msg = tool_error(
            &app,
            "log_time",
            json!({"id": "00000001", "minutes": 5, "ended": "teatime"}),
        )
        .await;
        assert!(msg.contains("YYYY-MM-DDTHH:MM"), "{msg}");
        let msg = tool_error(&app, "log_time", json!({"id": "WRK-9", "minutes": 5})).await;
        assert!(msg.contains("no task"), "{msg}");
    }

    #[tokio::test]
    async fn logged_at_a_set_time() {
        let app = TestApp::new().await;
        seed(&app).await;
        let out = tool(
            &app,
            "log_time",
            json!({"id": "00000003", "minutes": 45, "ended": "2026-12-01T10:00"}),
        )
        .await;
        assert_eq!(out["logged"]["started"], "2026-12-01T09:15");
        assert_eq!(out["logged"]["ended"], "2026-12-01T10:00");
        let r = tool(&app, "time_report", json!({"from": "2026-12-01"})).await;
        assert_eq!(r["total_minutes"], 45);
    }

    #[tokio::test]
    async fn limited_agents_only_touch_their_spaces() {
        let mut app = TestApp::with_proxy().await;
        app.router = app.router.layer(axum::Extension(
            "n8n=Personal;Claude=*"
                .parse::<crate::mcp::AgentSpaces>()
                .unwrap(),
        ));
        seed(&app).await;
        let text = |r: &Value| -> Value {
            serde_json::from_str(r["content"][0]["text"].as_str().unwrap())
                .unwrap_or_else(|_| r["content"][0]["text"].clone())
        };
        for (name, args) in [
            ("log_time", json!({"id": "00000001", "minutes": 5})),
            ("time_report", json!({"id": "00000001"})),
        ] {
            let r = tool_as(&app, "n8n", name, args.clone()).await;
            assert_eq!(r["isError"], true, "{name} {args}: {r}");
        }
        let r = tool_as(
            &app,
            "Claude",
            "log_time",
            json!({"id": "00000001", "minutes": 30}),
        )
        .await;
        assert_eq!(r["isError"], false, "{r}");
        let r = tool_as(
            &app,
            "n8n",
            "log_time",
            json!({"id": "00000003", "minutes": 5}),
        )
        .await;
        assert_eq!(r["isError"], false, "{r}");
        let today = crate::habits::server_today();
        let args = json!({"from": today.yesterday().unwrap().to_string(), "to": today.to_string()});
        let r = tool_as(&app, "n8n", "time_report", args).await;
        assert_eq!(text(&r)["total_minutes"], 5, "{r}");
    }

    #[tokio::test]
    async fn report_splits_your_time_from_agents() {
        // Agents are named only behind a login proxy; "-" is the owner himself.
        let app = TestApp::with_proxy().await;
        seed(&app).await;
        let run = |who: &'static str, name: &'static str, args: Value| {
            let app = &app;
            async move {
                let r = tool_as(app, who, name, args).await;
                assert_eq!(r["isError"], false, "{r}");
                serde_json::from_str::<Value>(r["content"][0]["text"].as_str().unwrap()).unwrap()
            }
        };
        let log = |minutes: i64| json!({"id": "00000001", "minutes": minutes, "ended": "2026-12-01T12:00"});
        let mine = run("-", "log_time", log(60)).await;
        assert!(mine["logged"].get("agent").is_none(), "{mine}");
        let r = run("Claude", "log_time", log(20)).await;
        assert_eq!(r["logged"]["agent"], "Claude");
        let report = run("-", "time_report", json!({"from": "2026-12-01"})).await;
        assert_eq!(report["total_minutes"], 80);
        assert_eq!(report["your_minutes"], 60);
        assert_eq!(report["agent_minutes"], 20);
        assert_eq!(report["spaces"][0]["tasks"][0]["agent_minutes"], 20);
        let agents: Vec<&Value> = report["entries"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["agent"] == "Claude")
            .collect();
        assert_eq!(agents.len(), 1);
        assert_eq!(agents[0]["minutes"], 20);
    }
}
