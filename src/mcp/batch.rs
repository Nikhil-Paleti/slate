//! `batch`: many changes in one call and one write. Steps run in order and
//! can name what they made (`as`) for later steps to use (`@name`). If any
//! step fails nothing is saved, and the error says which step and why. A
//! dry run does it all and then throws it away, to show what would happen.

use std::collections::HashMap;

use jiff::civil::Date;
use rusqlite::Connection;
use serde_json::{Value, json};

use super::names::Names;
use super::time::{self, TimerStep};
use super::tools::{Ctx, TOOLS, ToolError, ToolResult, unknown_argument};
use super::{canvas, checklist, habits, interests, links, projects, read, write};
use crate::engine::{LocalWriter, derived_id, id_prefix};

/// Most steps in one batch.
pub const MAX_STEPS: usize = 50;

/// The tools a step can run: every one that changes something.
const STEP_TOOLS: &[&str] = &[
    "create_task",
    "update_task",
    "add_checklist_items",
    "update_checklist_item",
    "link_tasks",
    "unlink_tasks",
    "place_on_canvas",
    "remove_from_canvas",
    "create_frame",
    "update_frame",
    "create_topic",
    "update_topic",
    "create_label",
    "create_habit",
    "update_habit",
    "check_in",
    "create_area",
    "update_area",
    "start_timer",
    "stop_timer",
    "log_time",
];

pub fn batch_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "steps": {
                "type": "array",
                "minItems": 1,
                "maxItems": MAX_STEPS,
                "items": {
                    "type": "object",
                    "properties": {
                        "tool": { "type": "string", "enum": STEP_TOOLS },
                        "args": { "type": "object", "description": "The tool's own arguments. Any text that is exactly @name stands for what an earlier step named name made: a task's short id, or a topic's, habit's, area's or label's id." },
                        "as": { "type": "string", "description": "A name for what this step makes or changes, for later steps to use as @name. Letters, digits, - and _." }
                    },
                    "required": ["tool", "args"],
                    "additionalProperties": false
                }
            },
            "dry_run": { "type": "boolean", "description": "Check every step and show the result, but save nothing. Default false." },
            "key": { "type": "string", "description": "A retry key, any text unique to this batch. If the call fails on the way back and you send the same batch with the same key, it isn't done twice: the answer is what the first run made. Only batches that make something (a task, topic, label, habit, area, checklist item, note, timer or logged time) can tell they ran." }
        },
        "required": ["steps"],
        "additionalProperties": false
    })
}

/// A step checked before anything runs.
struct Step {
    tool: &'static str,
    args: Value,
    name: Option<String>,
}

/// What a step made or changed.
enum Made {
    Task(String),
    Project(String),
    Label(Value),
    Habit(String),
    CheckIn(String, Date),
    Interest(String),
    Frame(String),
    Time(TimerStep),
}

fn parse(args: &Value) -> Result<Vec<Step>, ToolError> {
    let Some(list) = args["steps"].as_array().filter(|l| !l.is_empty()) else {
        return Err(ToolError("steps is a list of {tool, args, as}".into()));
    };
    if list.len() > MAX_STEPS {
        return Err(ToolError(format!(
            "at most {MAX_STEPS} steps at a time; split it into more batches"
        )));
    }
    let mut seen: Vec<String> = Vec::new();
    let mut steps = Vec::with_capacity(list.len());
    for (i, s) in list.iter().enumerate() {
        let at = |m: String| ToolError(format!("step {}: {m}", i + 1));
        let given = s["tool"].as_str().unwrap_or_default();
        let Some(tool) = STEP_TOOLS.iter().find(|t| **t == given) else {
            return Err(at(format!(
                "{given:?} can't run in a batch; steps run {}",
                STEP_TOOLS.join(", ")
            )));
        };
        let step_args = match &s["args"] {
            Value::Object(_) => s["args"].clone(),
            Value::Null => json!({}),
            _ => return Err(at("args must be an object".into())),
        };
        let spec = TOOLS
            .iter()
            .find(|t| t.name == *tool)
            .expect("every step tool is a tool");
        if let Some(e) = unknown_argument(spec, &step_args) {
            return Err(at(e.0));
        }
        let name = match &s["as"] {
            Value::Null => None,
            Value::String(n)
                if !n.is_empty()
                    && n.chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') =>
            {
                if seen.contains(n) {
                    return Err(at(format!("{n:?} names an earlier step already")));
                }
                seen.push(n.clone());
                Some(n.clone())
            }
            _ => return Err(at("as is a name of letters, digits, - and _".into())),
        };
        steps.push(Step {
            tool,
            args: step_args,
            name,
        });
    }
    Ok(steps)
}

/// Puts what earlier steps made in place of `@name` text.
fn substitute(v: &Value, refs: &HashMap<String, String>) -> Value {
    match v {
        Value::String(s) => match s.strip_prefix('@').and_then(|n| refs.get(n)) {
            Some(r) => json!(r),
            None => v.clone(),
        },
        Value::Array(a) => Value::Array(a.iter().map(|x| substitute(x, refs)).collect()),
        Value::Object(o) => Value::Object(
            o.iter()
                .map(|(k, x)| (k.clone(), substitute(x, refs)))
                .collect(),
        ),
        _ => v.clone(),
    }
}

fn run_step(
    w: &mut LocalWriter<'_>,
    names: &Names,
    tool: &str,
    args: &Value,
) -> Result<Made, ToolError> {
    Ok(match tool {
        "create_task" => Made::Task(write::create_task_in(w, names, args)?.0),
        "update_task" => Made::Task(write::update_task_in(w, names, args)?),
        "add_checklist_items" => Made::Task(checklist::add_checklist_items_in(w, names, args)?.0),
        "update_checklist_item" => {
            Made::Task(checklist::update_checklist_item_in(w, names, args)?.0)
        }
        "link_tasks" => Made::Task(links::link_tasks_in(w, names, args)?),
        "unlink_tasks" => Made::Task(links::unlink_tasks_in(w, names, args)?),
        "place_on_canvas" => Made::Task(canvas::place_on_canvas_in(w, names, args)?.2),
        "remove_from_canvas" => Made::Task(canvas::remove_from_canvas_in(w, names, args)?.2),
        "create_frame" => Made::Frame(canvas::create_frame_in(w, names, args)?.2),
        "update_frame" => Made::Frame(canvas::update_frame_in(w, names, args)?.2),
        "create_topic" => Made::Project(projects::create_project_in(w, names, args)?),
        "update_topic" => Made::Project(projects::update_project_in(w, names, args)?),
        "create_label" => Made::Label(projects::create_label_in(w, names, args)?),
        "create_habit" => Made::Habit(habits::create_habit_in(w, names, args)?),
        "update_habit" => Made::Habit(habits::update_habit_in(w, names, args)?),
        "check_in" => {
            let (id, date) = habits::check_in_in(w, names, args)?;
            Made::CheckIn(id, date)
        }
        "create_area" => Made::Interest(interests::create_interest_in(w, names, args)?),
        "update_area" => Made::Interest(interests::update_interest_in(w, names, args)?),
        "start_timer" => Made::Time(time::start_timer_in(w, names, args)?),
        "stop_timer" => Made::Time(time::stop_timer_in(w, names, args)?),
        "log_time" => Made::Time(time::log_time_in(w, names, args)?),
        other => return Err(ToolError(format!("{other} can't run in a batch"))),
    })
}

/// What `@name` becomes for what a step made.
fn reference(c: &Connection, made: &Made) -> rusqlite::Result<String> {
    let short = |id: &String| -> rusqlite::Result<String> {
        Ok(crate::rest::tasks::read(c, id)?
            .and_then(|t| t["identifier"].as_str().map(str::to_owned))
            .unwrap_or_else(|| id.clone()))
    };
    Ok(match made {
        Made::Task(id) => short(id)?,
        Made::Time(t) => match &t.task {
            Some(id) => short(id)?,
            None => String::new(),
        },
        Made::Project(id)
        | Made::Habit(id)
        | Made::CheckIn(id, _)
        | Made::Interest(id)
        | Made::Frame(id) => id.clone(),
        Made::Label(l) => l["name"].as_str().unwrap_or_default().to_owned(),
    })
}

/// What a step shows in the answer: the item as its own tool answers.
fn view(c: &Connection, names: &Names, made: &Made) -> Result<Value, ToolError> {
    match made {
        Made::Task(id) => {
            read::task_view(c, names, id)?.ok_or_else(|| ToolError("the task is gone".into()))
        }
        Made::Project(id) => Ok(projects::project_view(c, id)?),
        Made::Label(l) => Ok(l.clone()),
        Made::Habit(id) => habits::new_habit_view(c, id),
        Made::CheckIn(id, date) => habits::habit_view(c, id, *date),
        Made::Interest(id) => interests::interest_view(c, id),
        Made::Frame(id) => Ok(frame_view(c, id)?),
        Made::Time(t) => Ok(t.view(c)?),
    }
}

/// A frame a step drew: its id and name.
fn frame_view(c: &Connection, id: &str) -> rusqlite::Result<Value> {
    c.query_row("SELECT name FROM frames WHERE id = ?1", [id], |r| {
        Ok(json!({ "frame": id, "name": r.get::<_, String>(0)? }))
    })
}

/// Tables a batch can add rows to, and the kind of item each holds.
const MADE_IN: &[(&str, &str)] = &[
    ("tasks", "task"),
    ("checkitems", "checkitem"),
    ("projects", "topic"),
    ("labels", "label"),
    ("habits", "habit"),
    ("interests", "area"),
    ("frames", "frame"),
    ("timeentries", "timeentry"),
];

/// What a row with this id is, if a batch made one.
fn made_kind(c: &Connection, id: &str) -> rusqlite::Result<Option<&'static str>> {
    for (table, kind) in MADE_IN {
        let found: bool = c.query_row(
            &format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE id = ?1)"),
            [id],
            |r| r.get(0),
        )?;
        if found {
            return Ok(Some(kind));
        }
    }
    Ok(None)
}

/// When a batch with this key already ran: what it made, as it is now.
fn already_ran(c: &Connection, names: &Names, prefix: &str) -> Result<Option<Value>, ToolError> {
    let mut items: Vec<Value> = Vec::new();
    let mut n = 1;
    while let Some(kind) = made_kind(c, &derived_id(prefix, n))? {
        let id = derived_id(prefix, n);
        let item = match kind {
            "task" => read::task_view(c, names, &id)?,
            "checkitem" => {
                let task: String =
                    c.query_row("SELECT task_id FROM checkitems WHERE id = ?1", [&id], |r| {
                        r.get(0)
                    })?;
                read::task_view(c, names, &task)?
            }
            "topic" => Some(projects::project_view(c, &id)?),
            "label" => c
                .query_row(
                    "SELECT l.name, s.key FROM labels l LEFT JOIN spaces s ON s.id = l.space_id
                     WHERE l.id = ?1",
                    [&id],
                    |r| Ok(json!({ "name": r.get::<_, String>(0)?, "space": r.get::<_, Option<String>>(1)? })),
                )
                .ok(),
            "habit" => habits::new_habit_view(c, &id).ok(),
            "frame" => Some(frame_view(c, &id)?),
            "timeentry" => {
                let task: Option<String> = c.query_row(
                    "SELECT task_id FROM timeentries WHERE id = ?1",
                    [&id],
                    |r| r.get(0),
                )?;
                match task {
                    Some(t) => read::task_view(c, names, &t)?,
                    None => None,
                }
            }
            _ => interests::interest_view(c, &id).ok(),
        };
        if let Some(item) = item
            && !items
                .iter()
                .any(|i| *i == item || (i["id"].is_string() && i["id"] == item["id"]))
        {
            items.push(item);
        }
        n += 1;
    }
    Ok((n > 1).then(|| {
        json!({
            "already_done": true,
            "note": "a batch with this key already ran, so nothing was done again; these are the items it made, as they are now",
            "items": items,
        })
    }))
}

/// `batch`.
pub async fn batch(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let steps = parse(&args)?;
    let dry_run = args["dry_run"] == true;
    let only = ctx.spaces.clone();
    let author = ctx.author();
    let key = match &args["key"] {
        Value::Null => None,
        Value::String(k) if !k.trim().is_empty() => Some(format!(
            "batch\n{}\n{}\n{}",
            author.user,
            author.agent.as_deref().unwrap_or_default(),
            k.trim()
        )),
        _ => return Err(ToolError("key must be text".into())),
    };
    let run = move |w: &mut LocalWriter<'_>| -> anyhow::Result<Value> {
        if let Some(seed) = &key {
            let names = Names::load(w.tx(), only.as_deref())?;
            if let Some(done) =
                already_ran(w.tx(), &names, &id_prefix(seed)).map_err(anyhow::Error::new)?
            {
                return Ok(done);
            }
            w.derive_ids(seed);
        }
        let mut refs: HashMap<String, String> = HashMap::new();
        let mut made = Vec::with_capacity(steps.len());
        for (i, step) in steps.iter().enumerate() {
            // Names again each step, so a project or label made earlier in
            // the batch can be used by name.
            let names = Names::load(w.tx(), only.as_deref())?;
            let step_args = substitute(&step.args, &refs);
            let m = run_step(w, &names, step.tool, &step_args).map_err(|e| {
                anyhow::Error::new(ToolError(format!(
                    "step {} ({}): {}; nothing was saved",
                    i + 1,
                    step.tool,
                    e.0
                )))
            })?;
            if let Some(n) = &step.name {
                refs.insert(n.clone(), reference(w.tx(), &m)?);
            }
            made.push(m);
        }
        let names = Names::load(w.tx(), only.as_deref())?;
        let mut results = Vec::with_capacity(made.len());
        let mut tasks: Vec<Value> = Vec::new();
        for (i, (m, step)) in made.iter().zip(&steps).enumerate() {
            let item = view(w.tx(), &names, m).map_err(anyhow::Error::new)?;
            let touched = match m {
                Made::Task(_) => Some(item.clone()),
                Made::Time(TimerStep { task: Some(id), .. }) => {
                    read::task_view(w.tx(), &names, id).map_err(anyhow::Error::new)?
                }
                _ => None,
            };
            if let Some(t) = touched
                && !tasks.iter().any(|x| x["id"] == t["id"])
            {
                tasks.push(json!({ "id": t["id"], "title": t["title"], "space": t["space"] }));
            }
            let mut r = json!({ "step": i + 1, "tool": step.tool, "item": item });
            if let Some(n) = &step.name {
                r["as"] = json!(n);
            }
            results.push(r);
        }
        let mut out = json!({
            "steps": results,
            "tasks_by_space": names.by_space(tasks, "tasks", None),
        });
        if dry_run {
            out["dry_run"] = json!(true);
            out["note"] = json!("nothing was saved; run it again without dry_run to make it so");
        }
        Ok(out)
    };
    let out = if dry_run {
        ctx.engine.preview(author, run).await?
    } else {
        ctx.engine.write(author, run).await?
    };
    Ok(out)
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{flat, seed, tool, tool_error};
    use crate::testutil::TestApp;
    use serde_json::json;

    fn plan() -> serde_json::Value {
        json!({"steps": [
            {"tool": "create_topic", "args": {"space": "WRK", "name": "Kernels", "areas": ["CUDA"]}, "as": "k"},
            {"tool": "create_task", "as": "matmul",
             "args": {"space": "WRK", "title": "Write a matmul kernel", "topic": "@k",
                      "new_labels": ["cuda"], "checklist": ["Naive", "Tiled"]}},
            {"tool": "create_task",
             "args": {"space": "WRK", "title": "Benchmark it", "parent": "@matmul", "topic": "Kernels"}},
            {"tool": "update_checklist_item", "args": {"id": "@matmul", "item": 1, "done": true}},
            {"tool": "create_task", "args": {"space": "PER", "title": "Book a court"}}
        ]})
    }

    #[tokio::test]
    async fn runs_steps_with_names_in_one_call() {
        let app = TestApp::new().await;
        seed(&app).await;
        app.area("CUDA").await;
        let out = tool(&app, "batch", plan()).await;
        let steps = out["steps"].as_array().unwrap();
        assert_eq!(steps.len(), 5);
        assert_eq!(steps[0]["item"]["name"], "Kernels");
        assert_eq!(steps[1]["as"], "matmul");
        assert_eq!(steps[1]["item"]["id"], "WRK-3");
        assert_eq!(steps[1]["item"]["topic"], "Kernels");
        assert_eq!(steps[1]["item"]["labels"], json!(["cuda"]));
        // Every item shows as it ended up, after later steps.
        assert_eq!(steps[1]["item"]["checklist"][0]["done"], true);
        assert_eq!(steps[1]["item"]["children"][0]["id"], "WRK-4");
        assert_eq!(steps[2]["item"]["parent"], "WRK-3");
        assert_eq!(out["tasks_by_space"][0]["key"], "WRK");
        assert_eq!(
            flat(&json!({"spaces": out["tasks_by_space"]}), "tasks").len(),
            3,
            "WRK-3 counted once"
        );
        assert_eq!(out["tasks_by_space"][1]["tasks"][0]["id"], "PER-2");
        assert!(out.get("dry_run").is_none());
    }

    #[tokio::test]
    async fn dry_run_saves_nothing() {
        let app = TestApp::new().await;
        seed(&app).await;
        app.area("CUDA").await;
        let mut args = plan();
        args["dry_run"] = json!(true);
        let out = tool(&app, "batch", args).await;
        assert_eq!(out["dry_run"], true);
        assert_eq!(out["steps"][1]["item"]["id"], "WRK-3");
        let ctx = tool(&app, "get_context", json!({})).await;
        assert_eq!(ctx["spaces"][0]["topics"].as_array().unwrap().len(), 1);
        assert_eq!(ctx["spaces"][0]["open_tasks"], 1);
        // The real run gets the same short ids.
        let out = tool(&app, "batch", plan()).await;
        assert_eq!(out["steps"][1]["item"]["id"], "WRK-3");
    }

    #[tokio::test]
    async fn a_failed_step_saves_nothing() {
        let app = TestApp::new().await;
        seed(&app).await;
        let msg = tool_error(
            &app,
            "batch",
            json!({"steps": [
                {"tool": "create_task", "args": {"space": "WRK", "title": "One"}, "as": "one"},
                {"tool": "update_task", "args": {"id": "@one", "status": "in_progress", "estimate": "1h"}},
                {"tool": "update_task", "args": {"id": "@one", "labels": ["bugz"]}}
            ]}),
        )
        .await;
        assert!(
            msg.starts_with("step 3 (update_task): no label \"bugz\""),
            "{msg}"
        );
        assert!(msg.contains("did you mean \"bug\""), "{msg}");
        assert!(msg.ends_with("nothing was saved"), "{msg}");
        let ctx = tool(&app, "get_context", json!({})).await;
        assert_eq!(ctx["spaces"][0]["open_tasks"], 1);
    }

    #[tokio::test]
    async fn a_retry_key_keeps_a_batch_from_running_twice() {
        let app = TestApp::new().await;
        seed(&app).await;
        let args = json!({"key": "plan-42", "steps": [
            {"tool": "create_task", "as": "t", "args": {"space": "WRK", "title": "Profile the kernel"}},
            {"tool": "add_checklist_items", "args": {"id": "@t", "items": ["nsight"]}},
            {"tool": "update_task", "args": {"id": "WRK-1", "status": "in_progress", "estimate": 30}}
        ]});
        let mut dry = args.clone();
        dry["dry_run"] = json!(true);
        tool(&app, "batch", dry).await;
        let first = tool(&app, "batch", args.clone()).await;
        assert_eq!(
            first["steps"][0]["item"]["id"], "WRK-3",
            "the dry run didn't use the key up"
        );

        let again = tool(&app, "batch", args.clone()).await;
        assert_eq!(again["already_done"], true);
        assert_eq!(
            again["items"].as_array().unwrap().len(),
            2,
            "the task, once, and the one whose timer it started"
        );
        assert_eq!(again["items"][0]["id"], "WRK-3");
        assert_eq!(again["items"][1]["id"], "WRK-1");
        assert_eq!(again["items"][0]["checklist"][0]["text"], "nsight");
        let ctx = tool(&app, "get_context", json!({})).await;
        assert_eq!(ctx["spaces"][0]["open_tasks"], 2);

        // Another key is another batch.
        let mut other = args.clone();
        other["key"] = json!("plan-43");
        other["steps"][0]["args"]["title"] = json!("Profile the other kernel");
        let out = tool(&app, "batch", other).await;
        assert_eq!(out["steps"][0]["item"]["id"], "WRK-4");
    }

    #[tokio::test]
    async fn checks_the_steps_before_running() {
        let app = TestApp::new().await;
        seed(&app).await;
        let step = json!({"tool": "create_task", "args": {"space": "WRK", "title": "x"}});
        let cases = [
            (json!({"steps": []}), "steps is a list"),
            (json!({"steps": vec![step.clone(); 51]}), "at most 50 steps"),
            (
                json!({"steps": [{"tool": "list_tasks", "args": {}}]}),
                "step 1: \"list_tasks\" can't run in a batch",
            ),
            (
                json!({"steps": [{"tool": "create_task", "args": {"space": "WRK", "titel": "x"}}]}),
                "step 1: create_task has no argument \"titel\"",
            ),
            (
                json!({"steps": [
                    {"tool": "create_label", "args": {"name": "a"}, "as": "x"},
                    {"tool": "create_label", "args": {"name": "b"}, "as": "x"}
                ]}),
                "step 2: \"x\" names an earlier step",
            ),
            (
                json!({"steps": [{"tool": "create_label", "args": {"name": "a"}, "as": "a b"}]}),
                "step 1: as is a name",
            ),
        ];
        for (args, want) in cases {
            let msg = tool_error(&app, "batch", args).await;
            assert!(msg.starts_with(want), "{want}: {msg}");
        }
    }

    #[tokio::test]
    async fn runs_timer_steps() {
        let app = TestApp::new().await;
        seed(&app).await;
        let out = tool(
            &app,
            "batch",
            json!({"steps": [
                {"tool": "create_task", "as": "t", "args": {"space": "WRK", "title": "Tune the kernel"}},
                {"tool": "log_time", "args": {"id": "@t", "minutes": 30, "note": "first pass"}},
                {"tool": "start_timer", "args": {"id": "@t"}},
                {"tool": "start_timer", "args": {"id": "WRK-1"}},
                {"tool": "stop_timer", "args": {"id": "@t"}}
            ]}),
        )
        .await;
        let steps = out["steps"].as_array().unwrap();
        assert_eq!(steps[1]["item"]["logged"]["task"], "WRK-3");
        assert_eq!(steps[1]["item"]["logged"]["minutes"], 30);
        assert_eq!(steps[2]["item"]["started"]["task"], "WRK-3");
        assert_eq!(steps[4]["item"]["stopped"][0]["task"], "WRK-3");
        assert!(steps[4]["item"]["stopped"][0]["ended"].is_string());
        let timers = tool(&app, "get_timer", json!({})).await;
        assert_eq!(timers["timers"].as_array().unwrap().len(), 1);
        assert_eq!(timers["running"]["task"], "WRK-1");
        assert_eq!(
            flat(&json!({"spaces": out["tasks_by_space"]}), "tasks").len(),
            2,
            "each timed task once"
        );
    }

    #[tokio::test]
    async fn a_failed_timer_step_saves_nothing() {
        let app = TestApp::new().await;
        seed(&app).await;
        let msg = tool_error(
            &app,
            "batch",
            json!({"steps": [
                {"tool": "start_timer", "args": {"id": "WRK-1"}},
                {"tool": "log_time", "args": {"id": "WRK-1", "minutes": 0}}
            ]}),
        )
        .await;
        assert!(msg.starts_with("step 2 (log_time): minutes must"), "{msg}");
        let timers = tool(&app, "get_timer", json!({})).await;
        assert!(timers["timers"].as_array().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_retry_key_keeps_logged_time_from_counting_twice() {
        let app = TestApp::new().await;
        seed(&app).await;
        let args = json!({"key": "log-1", "steps": [
            {"tool": "log_time", "args": {"id": "WRK-1", "minutes": 45, "ended": "2026-12-01T12:00"}}
        ]});
        tool(&app, "batch", args.clone()).await;
        let again = tool(&app, "batch", args).await;
        assert_eq!(again["already_done"], true);
        assert_eq!(again["items"][0]["id"], "WRK-1");
        let report = tool(
            &app,
            "time_report",
            json!({"id": "WRK-1", "from": "2026-12-01"}),
        )
        .await;
        assert_eq!(report["total_minutes"], 45);
    }
}
