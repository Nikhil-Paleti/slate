//! Time tracking tools: log time after the fact, fix or remove what was
//! logged, and see where it went.
//! Times are shown in the server's time zone (`SLATE_TIMEZONE`) as
//! `YYYY-MM-DDTHH:MM`, and lengths in minutes, so agents never handle Unix
//! milliseconds.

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
use crate::rest::Fields;
use crate::timer;

/// Most entries a report lists one by one.
const MAX_REPORT_ENTRIES: usize = 200;

/// Longest stretch one entry takes: a day.
const MAX_MINUTES: i64 = 24 * 60;

/// When work ran and how long it took, for logging it and for fixing it.
fn span_props() -> Value {
    json!({
        "started": { "type": "string",
                     "description": "When it started, YYYY-MM-DDTHH:MM in the owner's time zone." },
        "ended": { "type": "string",
                   "description": "When it ended, YYYY-MM-DDTHH:MM in the owner's time zone." },
        "minutes": { "type": "integer", "minimum": 1, "maximum": MAX_MINUTES,
                     "description": "How long it took, in place of started or ended." },
        "note": { "type": "string" }
    })
}

pub fn log_time_schema() -> Value {
    let mut props = span_props();
    props["id"] = json!({ "type": "string", "description": "The task's short id, e.g. 7k3m9x2q." });
    props["minutes"]["description"] =
        json!("How long it took, in place of started or ended. Alone, the work ended just now.");
    json!({
        "type": "object",
        "properties": props,
        "required": ["id"],
        "additionalProperties": false
    })
}

/// The schema of the entry the time tools change.
fn entry_schema() -> Value {
    json!({ "type": "string", "description": "The entry's id, from get_task or time_report." })
}

pub fn update_time_schema() -> Value {
    let mut props = span_props();
    props["entry"] = entry_schema();
    props["task"] = json!({ "type": "string", "description": "Move it to this task (short id)." });
    props["minutes"]["description"] =
        json!("How long it took. Its start stays and its end moves, unless ended is sent too.");
    json!({
        "type": "object",
        "properties": props,
        "required": ["entry"],
        "additionalProperties": false
    })
}

pub fn delete_time_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "entry": entry_schema(),
            "restore": { "type": "boolean", "description": "true brings a deleted one back. Default false." }
        },
        "required": ["entry"],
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
        "entry": e["id"],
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

/// Most entries `get_task` lists.
const MAX_TASK_ENTRIES: usize = 50;

/// Puts a task's own time entries on it, newest first.
pub fn show_entries(c: &Connection, id: &str, task: &mut Value) -> rusqlite::Result<()> {
    let entries = timer::entries(c, id)?;
    if entries.is_empty() {
        return Ok(());
    }
    let list = entries.iter().take(MAX_TASK_ENTRIES).map(|e| {
        let mut e = entry(e);
        if let Some(o) = e.as_object_mut() {
            o.remove("task");
            o.remove("title");
        }
        e
    });
    task["time"]["entries"] = list.collect();
    if entries.len() > MAX_TASK_ENTRIES {
        task["time"]["more_entries"] = json!(entries.len() - MAX_TASK_ENTRIES);
    }
    Ok(())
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

/// A `started` or `ended` argument in Unix ms, if it was sent.
fn at(args: &Value, field: &str) -> Result<Option<i64>, ToolError> {
    match &args[field] {
        Value::Null => Ok(None),
        Value::String(s) => parse_time(s).map(Some).ok_or_else(|| {
            ToolError(format!(
                "{field} must be YYYY-MM-DDTHH:MM in the owner's time zone"
            ))
        }),
        _ => Err(ToolError(format!("{field} must be text"))),
    }
}

/// The start and end the arguments give, from two of `started`, `ended` and
/// `minutes`, with `was` for what they leave out.
fn span(args: &Value, was: (Option<i64>, i64)) -> Result<(i64, i64), ToolError> {
    let (started, ended) = (at(args, "started")?, at(args, "ended")?);
    let length = match &args["minutes"] {
        Value::Null => None,
        m => Some(
            m.as_i64()
                .filter(|m| (1..=MAX_MINUTES).contains(m))
                .ok_or_else(|| {
                    ToolError(format!(
                        "minutes must be a whole number from 1 to {MAX_MINUTES}"
                    ))
                })?
                * 60_000,
        ),
    };
    let (started, ended) = match (started, ended, length) {
        (Some(_), Some(_), Some(_)) => {
            return Err(ToolError("send two of started, ended and minutes".into()));
        }
        (Some(s), Some(e), None) => (s, e),
        (Some(s), None, Some(l)) => (s, s + l),
        (None, Some(e), Some(l)) => (e - l, e),
        (None, None, Some(l)) => match was.0 {
            Some(s) => (s, s + l),
            None => (was.1 - l, was.1),
        },
        (started, ended, None) => match started.or(was.0) {
            Some(s) if ended.is_some() || was.0.is_some() => (s, ended.unwrap_or(was.1)),
            _ => {
                return Err(ToolError(
                    "say when: started and ended, or minutes with either or alone".into(),
                ));
            }
        },
    };
    if ended <= started {
        return Err(ToolError("ended must be after started".into()));
    }
    if ended - started > MAX_MINUTES * 60_000 {
        return Err(ToolError(
            "that's more than a day; log each stretch of work on its own".into(),
        ));
    }
    timer::check_span(started, Some(ended), timer::now_ms()).map_err(|r| {
        // In the words of the arguments.
        ToolError(r.message.replace("_at", ""))
    })?;
    Ok((started, ended))
}

/// `log_time`'s work inside a write.
pub fn log_time_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<Logged, ToolError> {
    let given = args["id"].as_str().unwrap_or_default();
    let (started, ended) = span(args, (None, timer::now_ms()))?;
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

/// The entry with this id, `deleted` or not, if it's on a task the caller may see.
fn find_entry(
    c: &Connection,
    names: &Names,
    args: &Value,
    deleted: bool,
) -> Result<Logged, ToolError> {
    let given = args["entry"].as_str().unwrap_or_default().trim();
    let on: Option<Option<String>> = c
        .query_row(
            "SELECT task_id FROM timeentries WHERE id = ?1 AND deleted = ?2",
            rusqlite::params![given, deleted],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(Some(on)) = on
        && names.find_task(c, &on)?.is_some()
    {
        return Ok(Logged {
            task: on,
            entry: given.to_owned(),
        });
    }
    let what = if deleted { "deleted time" } else { "time" };
    Err(ToolError(format!(
        "no {what} entry {given:?}; get_task lists a task's"
    )))
}

/// `update_time`'s work inside a write.
pub fn update_time_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<Logged, ToolError> {
    let mut on = find_entry(w.tx(), names, args, false)?;
    let mut f = Fields::new();
    if ["started", "ended", "minutes"]
        .iter()
        .any(|k| !args[*k].is_null())
    {
        let was = match timer::span(w.tx(), &on.entry)? {
            Some((s, Some(e))) => (s, e),
            _ => (None, timer::now_ms()),
        };
        let (started, ended) = span(args, was)?;
        f.insert("started_at".into(), json!(started));
        f.insert("ended_at".into(), json!(ended));
    }
    match &args["note"] {
        Value::Null => {}
        Value::String(n) => {
            f.insert("note".into(), json!(n.trim()));
        }
        _ => return Err(ToolError("note must be text".into())),
    }
    if let Some(given) = args["task"].as_str() {
        on.task = task(w.tx(), names, given)??;
        f.insert("task_id".into(), json!(on.task));
    }
    if f.is_empty() {
        return Err(ToolError("nothing to change".into()));
    }
    crate::rest::time::edit_in(w, &on.entry, f)?;
    Ok(on)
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

/// `update_time`.
pub async fn update_time(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let done = in_write(ctx, move |w, names| update_time_in(w, names, &args)).await?;
    Ok(ctx.engine.db.call(move |c| Ok(done.view(c)?)).await?)
}

/// `delete_time`: answers with the entry as it was, or as it's back.
pub async fn delete_time(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let restore = super::delete::restoring(&args)?;
    in_write(ctx, move |w, names| {
        let on = find_entry(w.tx(), names, &args, restore)?;
        let was = timer::read(w.tx(), &on.entry)?;
        w.set(Entity::TimeEntry, &on.entry, "deleted", json!(!restore))?;
        Ok(match restore {
            true => on.view(w.tx())?,
            false => json!({ "deleted": was.as_ref().map(entry) }),
        })
    })
    .await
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
    async fn logged_from_one_time_to_another_then_fixed_and_removed() {
        let app = TestApp::new().await;
        seed(&app).await;
        let log = |more: Value| {
            let mut args = json!({"id": "00000003"});
            for (k, v) in more.as_object().unwrap() {
                args[k] = v.clone();
            }
            args
        };
        let from_to = json!({"started": "2026-12-01T10:00", "ended": "2026-12-01T16:00"});
        let e = tool(&app, "log_time", log(from_to)).await["logged"].clone();
        assert_eq!(e["minutes"], 360);
        let long = json!({"started": "2026-12-02T09:00", "minutes": 30});
        let other = tool(&app, "log_time", log(long)).await["logged"].clone();
        assert_eq!(other["ended"], "2026-12-02T09:30");
        for (args, why) in [
            (json!({}), "say when"),
            (json!({"started": "2026-12-01T10:00"}), "say when"),
            (json!({"ended": "2026-12-01T10:00"}), "say when"),
            (
                json!({"started": "2026-12-01T10:00", "ended": "2026-12-01T11:00", "minutes": 5}),
                "two of",
            ),
            (
                json!({"started": "2026-12-01T10:00", "ended": "2026-12-01T09:00"}),
                "after started",
            ),
            (
                json!({"started": "2026-12-01T10:00", "ended": "2026-12-03T09:00"}),
                "more than a day",
            ),
            (
                json!({"started": "2099-12-01T10:00", "minutes": 5}),
                "started is in the future",
            ),
        ] {
            let msg = tool_error(&app, "log_time", log(args.clone())).await;
            assert!(msg.contains(why), "{args}: {msg}");
        }

        // The task lists what's on it, newest first, each with its id.
        let task = tool(&app, "get_task", json!({"id": "00000003"})).await;
        assert_eq!(task["time"]["minutes"], 390);
        assert_eq!(task["time"]["entries"][0]["entry"], other["entry"]);
        assert_eq!(task["time"]["entries"][1]["entry"], e["entry"]);
        assert!(task["time"]["entries"][0].get("title").is_none(), "{task}");

        let fix = async |more: Value| {
            let mut args = log(more);
            args.as_object_mut().unwrap().remove("id");
            args["entry"] = e["entry"].clone();
            tool(&app, "update_time", args).await["logged"].clone()
        };
        // Its start stays when only its length or end changes.
        let fixed = fix(json!({"minutes": 90, "note": "with a break"})).await;
        assert_eq!(
            (&fixed["started"], &fixed["ended"], &fixed["note"]),
            (
                &json!("2026-12-01T10:00"),
                &json!("2026-12-01T11:30"),
                &json!("with a break")
            )
        );
        assert_eq!(
            fix(json!({"ended": "2026-12-01T12:00"})).await["minutes"],
            120
        );
        assert_eq!(
            fix(json!({"started": "2026-12-01T11:00"})).await["minutes"],
            60
        );
        let early = fix(json!({"started": "2026-11-30T08:00", "minutes": 15})).await;
        assert_eq!(early["ended"], "2026-11-30T08:15");
        assert_eq!(fix(json!({"task": "00000001"})).await["task"], "00000001");
        let id = &e["entry"];
        let msg = tool_error(&app, "update_time", json!({ "entry": id })).await;
        assert!(msg.contains("nothing to change"), "{msg}");
        let msg = tool_error(&app, "update_time", json!({"entry": "x", "minutes": 5})).await;
        assert!(msg.contains("no time entry"), "{msg}");

        let gone = tool(&app, "delete_time", json!({ "entry": id })).await;
        assert_eq!(gone["deleted"]["minutes"], 15);
        let task = tool(&app, "get_task", json!({"id": "00000001"})).await;
        assert!(task.get("time").is_none(), "{task}");
        let msg = tool_error(&app, "delete_time", json!({ "entry": id })).await;
        assert!(msg.contains("no time entry"), "{msg}");
        let back = tool(&app, "delete_time", json!({"entry": id, "restore": true})).await;
        assert_eq!(back["logged"]["minutes"], 15);

        // In a batch, and by what a step made.
        let out = tool(
            &app,
            "batch",
            json!({"steps": [
                {"tool": "update_time", "args": {"entry": id, "minutes": 20}, "as": "t"},
                {"tool": "log_time", "args": {"id": "@t", "started": "2026-12-01T08:00", "minutes": 5}}
            ]}),
        )
        .await;
        assert_eq!(out["steps"][0]["item"]["logged"]["minutes"], 20);
        assert_eq!(out["steps"][1]["item"]["logged"]["task"], "00000001");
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
        let entry = text(&r)["logged"]["entry"].clone();
        for name in ["update_time", "delete_time"] {
            let mut args = json!({ "entry": entry });
            if name == "update_time" {
                args["minutes"] = json!(5);
            }
            let r = tool_as(&app, "n8n", name, args).await;
            assert_eq!(r["isError"], true, "{name}: {r}");
        }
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
