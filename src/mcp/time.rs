//! Time tracking tools: start and stop timers, see what runs, log time
//! after the fact and see where time went. Times are shown in the server's
//! time zone (`SLATE_TIMEZONE`) as `YYYY-MM-DDTHH:MM`, and lengths in
//! minutes, so agents never handle Unix milliseconds.

use jiff::Timestamp;
use jiff::civil::DateTime;
use rusqlite::{Connection, OptionalExtension};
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

pub fn start_timer_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "id": { "type": "string", "description": "The task's short id, e.g. PER-12." },
            "note": { "type": "string", "description": "What the time is for, if worth saying." },
            "switch": { "type": "boolean",
                        "description": "Stop the other running timers first. Only when the owner says they're switching." }
        },
        "required": ["id"],
        "additionalProperties": false
    })
}

pub fn stop_timer_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "id": { "type": "string",
                    "description": "Stop only this task's timer (short id). Every timer if left out." }
        },
        "additionalProperties": false
    })
}

pub fn no_args_schema() -> Value {
    json!({ "type": "object", "properties": {}, "additionalProperties": false })
}

pub fn log_time_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "id": { "type": "string", "description": "The task's short id, e.g. PER-12." },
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
    match e["ended_at"].as_i64() {
        Some(end) => {
            o.insert("ended".into(), local(end));
        }
        None => {
            o.insert("running".into(), json!(true));
        }
    }
    if e["note"].as_str().is_some_and(|n| !n.is_empty()) {
        o.insert("note".into(), e["note"].clone());
    }
    if let Some(agent) = e["agent"].as_str() {
        o.insert("agent".into(), json!(agent));
    }
    out
}

/// Whether the caller may see an entry's task: whether it's in a space the
/// caller sees, even once deleted, as in `time_report`.
fn visible(c: &Connection, names: &Names, e: &Value) -> rusqlite::Result<bool> {
    let id = e["task_id"].as_str().unwrap_or_default();
    if id.is_empty() {
        return Ok(true);
    }
    let space: Option<String> = c
        .query_row("SELECT space_id FROM tasks WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .optional()?
        .flatten();
    Ok(space.is_some_and(|s| names.space_key(&s).is_some()))
}

/// The task an agent named, if it may see it: its id.
fn task(c: &Connection, names: &Names, given: &str) -> rusqlite::Result<Result<String, ToolError>> {
    Ok(match names.find_task(c, given)? {
        None => Err(ToolError(format!("no task {given:?}"))),
        Some(i) => Ok(i["id"].as_str().unwrap_or_default().to_owned()),
    })
}

/// The running timers the caller may see, the one started last first.
fn running(c: &Connection, names: &Names) -> rusqlite::Result<Vec<Value>> {
    let mut out = Vec::new();
    for e in timer::running_all(c)? {
        if visible(c, names, &e)? {
            out.push(e);
        }
    }
    Ok(out)
}

/// `get_timer`.
pub async fn get_timer(ctx: &Ctx<'_>) -> ToolResult {
    let only = ctx.spaces.clone();
    let found = ctx
        .engine
        .db
        .call(move |c| {
            let names = Names::load(c, only.as_deref())?;
            Ok(running(c, &names)?)
        })
        .await?;
    let timers: Vec<Value> = found.iter().map(entry).collect();
    Ok(json!({ "running": timers.first(), "timers": timers }))
}

/// What a timer step did: the entries it started, stopped or logged, and
/// the task it was on (none when it stopped every timer).
#[derive(Default)]
pub struct TimerStep {
    pub task: Option<String>,
    pub started: Vec<String>,
    pub stopped: Vec<String>,
    pub logged: Vec<String>,
}

impl TimerStep {
    /// Every entry it touched, as `timer_view` shows them.
    pub fn view(&self, c: &Connection) -> rusqlite::Result<Value> {
        let read = |ids: &[String]| -> rusqlite::Result<Vec<Value>> {
            let mut out = Vec::new();
            for id in ids {
                if let Some(e) = timer::read(c, id)? {
                    out.push(entry(&e));
                }
            }
            Ok(out)
        };
        let mut out = json!({});
        if !self.started.is_empty() {
            out["started"] = json!(read(&self.started)?.first());
        }
        if !self.stopped.is_empty() {
            out["stopped"] = json!(read(&self.stopped)?);
        }
        if !self.logged.is_empty() {
            out["logged"] = json!(read(&self.logged)?.first());
        }
        if self.started.is_empty() && self.stopped.is_empty() && self.logged.is_empty() {
            out["stopped"] = json!([]);
            out["message"] = json!("no timer was running");
        }
        Ok(out)
    }
}

/// `start_timer`'s work inside a write, as `start_timer` and `batch` run it.
pub fn start_timer_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<TimerStep, ToolError> {
    let given = args["id"].as_str().unwrap_or_default();
    let note = match &args["note"] {
        Value::Null => String::new(),
        Value::String(n) => n.trim().to_owned(),
        _ => return Err(ToolError("note must be text".into())),
    };
    let switch = match &args["switch"] {
        Value::Null => false,
        Value::Bool(b) => *b,
        _ => return Err(ToolError("switch must be true or false".into())),
    };
    let id = task(w.tx(), names, given)??;
    // Switching stops only the timers the caller can see.
    let others: Vec<String> = if switch {
        running(w.tx(), names)?
            .iter()
            .filter_map(|e| e["task_id"].as_str())
            .filter(|t| *t != id)
            .map(str::to_owned)
            .collect()
    } else {
        Vec::new()
    };
    let now = timer::now_ms();
    let mut stopped = Vec::new();
    for t in &others {
        stopped.extend(timer::stop_task(w, t, now)?);
    }
    let (started, _) = timer::start(w, &id, now, &note, false)?;
    Ok(TimerStep {
        task: Some(id),
        started: vec![started],
        stopped,
        ..TimerStep::default()
    })
}

/// `stop_timer`'s work inside a write: one task's timer, or every one the
/// caller can see.
pub fn stop_timer_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<TimerStep, ToolError> {
    let (one, tasks) = match &args["id"] {
        Value::Null => (
            None,
            running(w.tx(), names)?
                .iter()
                .filter_map(|e| e["task_id"].as_str().map(str::to_owned))
                .collect(),
        ),
        Value::String(given) => {
            let id = task(w.tx(), names, given)??;
            (Some(id.clone()), vec![id])
        }
        _ => {
            return Err(ToolError(
                "id must be a task's short id, e.g. PER-12".into(),
            ));
        }
    };
    let now = timer::now_ms();
    let mut stopped = Vec::new();
    for t in &tasks {
        stopped.extend(timer::stop_task(w, t, now)?);
    }
    Ok(TimerStep {
        task: one,
        stopped,
        ..TimerStep::default()
    })
}

/// `log_time`'s work inside a write.
pub fn log_time_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<TimerStep, ToolError> {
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
    // The end before the start, so it never looks like a running timer.
    w.set(Entity::TimeEntry, &key, "task_id", json!(id))?;
    w.set(Entity::TimeEntry, &key, "ended_at", json!(ended))?;
    w.set(Entity::TimeEntry, &key, "note", json!(note))?;
    w.set(Entity::TimeEntry, &key, "deleted", json!(false))?;
    w.set(Entity::TimeEntry, &key, "started_at", json!(started))?;
    Ok(TimerStep {
        task: Some(id),
        logged: vec![key],
        ..TimerStep::default()
    })
}

/// Runs a timer step in a write of its own and answers with what it did.
async fn timer_tool(
    ctx: &Ctx<'_>,
    args: Value,
    step: fn(&mut LocalWriter<'_>, &Names, &Value) -> Result<TimerStep, ToolError>,
) -> ToolResult {
    let done = in_write(ctx, move |w, names| step(w, names, &args)).await?;
    Ok(ctx.engine.db.call(move |c| Ok(done.view(c)?)).await?)
}

/// `start_timer`.
pub async fn start_timer(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    timer_tool(ctx, args, start_timer_in).await
}

/// `stop_timer`: one task's timer, or every one the caller can see.
pub async fn stop_timer(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    timer_tool(ctx, args, stop_timer_in).await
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
    timer_tool(ctx, args, log_time_in).await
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
            let spaces = names.space_ids();
            let (entries, total) =
                timer::report(c, start, end, task_id.as_deref(), spaces.as_deref())?;
            Ok(Ok((entries, total, names)))
        })
        .await??;

    // Time by task, most first, with the part agents' timers ran.
    let mut by: Vec<(Value, Value, i64, i64)> = Vec::new();
    for e in &entries {
        let key = e["task"].clone();
        let ms = e["in_range_ms"].as_i64().unwrap_or_default();
        let agents = if e["agent"].is_string() { ms } else { 0 };
        match by.iter_mut().find(|(k, ..)| *k == key) {
            Some(row) => {
                row.2 += ms;
                row.3 += agents;
            }
            None => by.push((key, e["task_title"].clone(), ms, agents)),
        }
    }
    by.sort_by_key(|b| std::cmp::Reverse(b.2));
    let agent_ms: i64 = by.iter().map(|b| b.3).sum();
    let listed: Vec<Value> = entries.iter().take(MAX_REPORT_ENTRIES).map(entry).collect();
    // Time by space (Work, Personal), each with its tasks.
    let tasks: Vec<Value> = by
        .iter()
        .map(|(id, title, ms, agents)| {
            let space = id.as_str().and_then(|i| i.rsplit_once('-')).map(|(k, _)| k);
            let mut t = json!({ "id": id, "title": title, "minutes": minutes(*ms), "space": space, "ms": ms });
            if *agents > 0 {
                t["agent_minutes"] = json!(minutes(*agents));
            }
            t
        })
        .collect();
    let mut spaces = names.by_space(tasks, "tasks", None);
    for s in &mut spaces {
        let list = s["tasks"].as_array_mut().expect("a list");
        let ms: i64 = list.iter().filter_map(|t| t["ms"].as_i64()).sum();
        for t in list.iter_mut() {
            let t = t.as_object_mut().expect("an object");
            t.remove("ms");
            t.remove("space");
        }
        s["minutes"] = json!(minutes(ms));
    }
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
        // Timers overlapped: each task got its full time.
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
    async fn start_switch_and_stop() {
        let app = TestApp::new().await;
        seed(&app).await;
        let none = tool(&app, "get_timer", json!({})).await;
        assert_eq!(none["running"], Value::Null);
        assert_eq!(none["timers"], json!([]));

        let out = tool(&app, "start_timer", json!({"id": "wrk-1", "note": "repro"})).await;
        assert_eq!(out["started"]["task"], "WRK-1");
        assert_eq!(out["started"]["running"], true);
        assert_eq!(out["started"]["note"], "repro");
        assert!(out.get("stopped").is_none());

        // A second runs beside the first.
        let out = tool(&app, "start_timer", json!({"id": "PER-1"})).await;
        assert!(out.get("stopped").is_none(), "{out}");
        let now = tool(&app, "get_timer", json!({})).await;
        assert_eq!(now["running"]["task"], "PER-1");
        assert_eq!(now["running"]["title"], "Buy groceries");
        assert_eq!(now["timers"].as_array().unwrap().len(), 2);

        // Stopping one task leaves the other.
        let out = tool(&app, "stop_timer", json!({"id": "WRK-1"})).await;
        assert_eq!(out["stopped"][0]["task"], "WRK-1");
        assert!(out["stopped"][0]["ended"].is_string());
        let now = tool(&app, "get_timer", json!({})).await;
        assert_eq!(now["timers"].as_array().unwrap().len(), 1);

        // Switching stops the others.
        let out = tool(&app, "start_timer", json!({"id": "WRK-1", "switch": true})).await;
        assert_eq!(out["stopped"][0]["task"], "PER-1", "{out}");

        tool(&app, "start_timer", json!({"id": "PER-1"})).await;
        let out = tool(&app, "stop_timer", json!({})).await;
        assert_eq!(
            out["stopped"].as_array().unwrap().len(),
            2,
            "stops them all"
        );
        let out = tool(&app, "stop_timer", json!({})).await;
        assert_eq!(out["stopped"], json!([]));

        let task = tool(&app, "get_task", json!({"id": "WRK-1"})).await;
        assert_eq!(task["time"]["running"], false);
    }

    #[tokio::test]
    async fn deleting_the_task_stops_its_timer() {
        let app = TestApp::new().await;
        seed(&app).await;
        tool(&app, "start_timer", json!({"id": "WRK-1"})).await;
        let (status, _) = app
            .request(axum::http::Method::DELETE, "/api/tasks/a", None)
            .await;
        assert!(status.is_success(), "{status}");
        let now = tool(&app, "get_timer", json!({})).await;
        assert_eq!(now["running"], Value::Null);
        let out = tool(&app, "start_timer", json!({"id": "PER-1"})).await;
        assert!(out.get("stopped").is_none(), "{out}");

        tool(&app, "stop_timer", json!({})).await;

        // A timer left running on a deleted task from before this rule
        // still shows, and can be stopped.
        app.engine
            .db
            .call(|c| {
                c.execute(
                    "UPDATE timeentries SET ended_at = NULL WHERE task_id = 'a'",
                    [],
                )?;
                Ok(())
            })
            .await
            .unwrap();
        let now = tool(&app, "get_timer", json!({})).await;
        assert_eq!(now["running"]["task"], "WRK-1", "{now}");
        let out = tool(&app, "stop_timer", json!({})).await;
        assert_eq!(out["stopped"][0]["task"], "WRK-1", "{out}");
    }

    #[tokio::test]
    async fn log_time_and_report() {
        let app = TestApp::new().await;
        seed(&app).await;
        let out = tool(
            &app,
            "log_time",
            json!({"id": "WRK-1", "minutes": 90, "note": "pairing"}),
        )
        .await;
        assert_eq!(out["logged"]["minutes"], 90);
        assert_eq!(out["logged"]["note"], "pairing");
        assert!(out["logged"].get("running").is_none());
        tool(&app, "log_time", json!({"id": "PER-1", "minutes": 20})).await;
        tool(&app, "log_time", json!({"id": "WRK-1", "minutes": 10})).await;

        let task = tool(&app, "get_task", json!({"id": "WRK-1"})).await;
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
        assert_eq!(r["spaces"][0]["key"], "WRK");
        assert_eq!(r["spaces"][0]["minutes"], 100);
        assert_eq!(
            r["spaces"][0]["tasks"][0],
            json!({"id": "WRK-1", "title": "Fix login bug", "minutes": 100})
        );
        assert_eq!(r["spaces"][1]["key"], "PER");
        assert_eq!(r["spaces"][1]["minutes"], 20);
        assert_eq!(r["entries"].as_array().unwrap().len(), 3);
        let r = tool(
            &app,
            "time_report",
            json!({"from": yesterday.to_string(), "to": today.to_string(), "id": "PER-1"}),
        )
        .await;
        assert_eq!(r["total_minutes"], 20);

        let msg = tool_error(&app, "log_time", json!({"id": "WRK-1", "minutes": 0})).await;
        assert!(msg.contains("minutes"), "{msg}");
        let msg = tool_error(
            &app,
            "log_time",
            json!({"id": "WRK-1", "minutes": 5, "ended": "2099-01-01T10:00"}),
        )
        .await;
        assert!(msg.contains("future"), "{msg}");
        let msg = tool_error(
            &app,
            "log_time",
            json!({"id": "WRK-1", "minutes": 5, "ended": "teatime"}),
        )
        .await;
        assert!(msg.contains("YYYY-MM-DDTHH:MM"), "{msg}");
        let msg = tool_error(&app, "start_timer", json!({"id": "WRK-9"})).await;
        assert!(msg.contains("no task"), "{msg}");
    }

    #[tokio::test]
    async fn logged_at_a_set_time() {
        let app = TestApp::new().await;
        seed(&app).await;
        let out = tool(
            &app,
            "log_time",
            json!({"id": "PER-1", "minutes": 45, "ended": "2026-12-01T10:00"}),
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
            "n8n=PER;Claude=*"
                .parse::<crate::mcp::AgentSpaces>()
                .unwrap(),
        ));
        seed(&app).await;
        let text = |r: &Value| -> Value {
            serde_json::from_str(r["content"][0]["text"].as_str().unwrap())
                .unwrap_or_else(|_| r["content"][0]["text"].clone())
        };
        let r = tool_as(&app, "Claude", "start_timer", json!({"id": "WRK-1"})).await;
        assert_eq!(r["isError"], false, "{r}");
        let r = tool_as(&app, "n8n", "get_timer", json!({})).await;
        assert_eq!(text(&r)["running"], Value::Null, "a Work timer is hidden");
        let r = tool_as(&app, "n8n", "stop_timer", json!({})).await;
        assert_eq!(
            text(&r)["stopped"],
            json!([]),
            "it leaves the hidden timer: {r}"
        );
        let r = tool_as(
            &app,
            "n8n",
            "start_timer",
            json!({"id": "PER-1", "switch": true}),
        )
        .await;
        assert_eq!(r["isError"], false, "{r}");
        assert!(
            text(&r).get("stopped").is_none(),
            "switching skips the hidden timer: {r}"
        );
        let r = tool_as(&app, "Claude", "get_timer", json!({})).await;
        assert_eq!(
            text(&r)["timers"].as_array().unwrap().len(),
            2,
            "the Work timer still runs: {r}"
        );
        let r = tool_as(&app, "n8n", "stop_timer", json!({"id": "WRK-1"})).await;
        assert_eq!(r["isError"], true, "{r}");
        for (name, args) in [
            ("start_timer", json!({"id": "WRK-1"})),
            ("log_time", json!({"id": "WRK-1", "minutes": 5})),
            ("time_report", json!({"id": "WRK-1"})),
        ] {
            let r = tool_as(&app, "n8n", name, args.clone()).await;
            assert_eq!(r["isError"], true, "{name} {args}: {r}");
        }
        let r = tool_as(
            &app,
            "Claude",
            "log_time",
            json!({"id": "WRK-1", "minutes": 30}),
        )
        .await;
        assert_eq!(r["isError"], false, "{r}");
        let r = tool_as(
            &app,
            "n8n",
            "log_time",
            json!({"id": "PER-1", "minutes": 5}),
        )
        .await;
        assert_eq!(r["isError"], false, "{r}");
        let today = crate::habits::server_today();
        let args = json!({"from": today.yesterday().unwrap().to_string(), "to": today.to_string()});
        let r = tool_as(&app, "n8n", "time_report", args).await;
        assert_eq!(text(&r)["total_minutes"], 5, "{r}");

        let r = tool_as(&app, "n8n", "get_timer", json!({})).await;
        assert_eq!(text(&r)["running"]["task"], "PER-1");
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
        let log =
            |minutes: i64| json!({"id": "WRK-1", "minutes": minutes, "ended": "2026-12-01T12:00"});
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
