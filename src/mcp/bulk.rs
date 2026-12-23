//! `update_tasks`: one change to every task a filter matches. The caller
//! says how many tasks it expects the filter to match, from a list_tasks
//! call, and nothing changes unless that's how many it matches now, so a
//! filter wider than meant can't touch work nobody looked at.

use serde_json::{Value, json};

use super::names::Names;
use super::read::{Filter, list_tasks_schema};
use super::tools::{Ctx, TOOLS, ToolError, ToolResult, unknown_argument};
use super::write::{self, update_task_schema};

/// Most tasks one call changes.
pub const MAX_TASKS: i64 = 100;

/// list_tasks' arguments that pick tasks, without its sort and limit.
fn where_schema() -> Value {
    let mut s = list_tasks_schema();
    let props = s["properties"].as_object_mut().expect("properties");
    props.remove("sort");
    props.remove("limit");
    s
}

/// update_task's arguments for one task alone: which, and where it goes.
const ONE_TASK: &[&str] = &["id", "before", "after"];

/// update_task's arguments, without [`ONE_TASK`]: what to change.
fn set_schema() -> Value {
    let mut s = update_task_schema();
    let props = s["properties"].as_object_mut().expect("properties");
    props.retain(|k, _| !ONE_TASK.contains(&k.as_str()));
    if let Some(r) = s["required"].as_array_mut() {
        r.retain(|k| k != "id");
    }
    s
}

pub fn update_tasks_schema() -> Value {
    let mut wh = where_schema();
    wh["description"] = json!(
        "Which tasks, as list_tasks takes it: open tasks in every space unless it says otherwise."
    );
    let mut set = set_schema();
    set["description"] = json!("What to change on each, as update_task takes it (without id).");
    json!({
        "type": "object",
        "properties": {
            "where": wh,
            "expect": { "type": "integer", "minimum": 1, "maximum": MAX_TASKS,
                        "description": "How many tasks the filter matches, from a list_tasks call with the same filter. Nothing changes if it matches another number." },
            "set": set,
            "dry_run": { "type": "boolean", "description": "Check it and show the result, but save nothing. Default false." }
        },
        "required": ["where", "expect", "set"],
        "additionalProperties": false
    })
}

/// Names a few of the tasks, for an error.
fn some_of(rows: &[Value]) -> String {
    let mut ids: Vec<&str> = rows
        .iter()
        .take(5)
        .filter_map(|r| r["short_id"].as_str())
        .collect();
    if rows.len() > 5 {
        ids.push("…");
    }
    ids.join(", ")
}

/// `update_tasks`.
pub async fn update_tasks(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let Some(expect) = args["expect"]
        .as_i64()
        .filter(|n| (1..=MAX_TASKS).contains(n))
    else {
        return Err(ToolError(format!(
            "expect is how many tasks the filter matches, 1 to {MAX_TASKS}; count them with list_tasks first"
        )));
    };
    let wh = match &args["where"] {
        Value::Object(_) => args["where"].clone(),
        _ => return Err(ToolError("where is an object of list_tasks filters".into())),
    };
    let spec = |name: &str| TOOLS.iter().find(|t| t.name == name).expect("a tool");
    if let Some(given) = wh.as_object().and_then(|o| {
        o.keys().find(|k| {
            !where_schema()["properties"]
                .as_object()
                .is_some_and(|p| p.contains_key(*k))
        })
    }) {
        return Err(ToolError(format!(
            "where has no filter {given:?}; it takes list_tasks' filters except sort and limit"
        )));
    }
    let set = match &args["set"] {
        Value::Object(o) if ONE_TASK.iter().any(|k| o.contains_key(*k)) => {
            return Err(ToolError(
                "set changes every task the filter matches, so it takes no id, before or after"
                    .into(),
            ));
        }
        Value::Object(o) if !o.is_empty() => args["set"].clone(),
        _ => {
            return Err(ToolError(
                "set is what to change, as update_task takes it".into(),
            ));
        }
    };
    let mut probe = set.clone();
    probe["id"] = json!("");
    if let Some(e) = unknown_argument(spec("update_task"), &probe) {
        return Err(ToolError(e.0.replacen("update_task", "set", 1)));
    }
    let dry_run = args["dry_run"] == true;
    let mut filter = Filter::parse(&wh)?;
    let only = ctx.spaces.clone();
    let run = move |w: &mut crate::engine::LocalWriter<'_>| -> anyhow::Result<Value> {
        let names = Names::load(w.tx(), only.as_deref())?;
        let rows = filter
            .run(w.tx(), &names, MAX_TASKS + 1)
            .map_err(anyhow::Error::new)?;
        let n = rows.len() as i64;
        if n != expect {
            let count = if n > MAX_TASKS {
                format!("more than {MAX_TASKS} tasks")
            } else if n == 1 {
                "1 task".to_owned()
            } else {
                format!("{n} tasks")
            };
            let which = if n == 0 {
                String::new()
            } else {
                format!(" ({})", some_of(&rows))
            };
            return Err(anyhow::Error::new(ToolError(format!(
                "the filter matches {count}{which}, not {expect}; nothing was changed. Check them with list_tasks and send the count you mean"
            ))));
        }
        let mut ids = Vec::with_capacity(rows.len());
        for row in &rows {
            let short = row["short_id"].as_str().unwrap_or_default().to_owned();
            // Names again each time, so labels new_labels made are found.
            let names = Names::load(w.tx(), only.as_deref())?;
            let mut step = set.clone();
            step["id"] = json!(short);
            let id = write::update_task_in(w, &names, &step).map_err(|e| {
                anyhow::Error::new(ToolError(format!("{short}: {}; nothing was changed", e.0)))
            })?;
            ids.push(id);
        }
        let names = Names::load(w.tx(), only.as_deref())?;
        let mut tasks = Vec::with_capacity(ids.len());
        for id in &ids {
            if let Some(t) = crate::rest::tasks::read(w.tx(), id)? {
                tasks.push(names.task(&t, None, false));
            }
        }
        let mut out = json!({
            "updated": ids.len(),
            "tasks_by_space": names.by_space(tasks, "tasks", None),
        });
        if dry_run {
            out["dry_run"] = json!(true);
            out["note"] = json!("nothing was saved; run it again without dry_run to make it so");
        }
        Ok(out)
    };
    let author = ctx.author();
    let out = if dry_run {
        ctx.engine.preview(author, run).await?
    } else {
        ctx.engine.write(author, run).await?
    };
    Ok(out)
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{seed, tool, tool_error};
    use crate::testutil::TestApp;
    use serde_json::json;

    async fn add(app: &TestApp, title: &str) {
        tool(
            app,
            "create_task",
            json!({"space": "WRK", "title": title, "labels": ["bug"]}),
        )
        .await;
    }

    #[tokio::test]
    async fn changes_every_task_the_filter_matches() {
        let app = TestApp::new().await;
        seed(&app).await;
        add(&app, "Crash on save").await;
        add(&app, "Typo in footer").await;
        let out = tool(
            &app,
            "update_tasks",
            json!({"where": {"space": "WRK", "label": "bug"}, "expect": 3,
                   "set": {"priority": "high", "add_labels": ["errand"]}}),
        )
        .await;
        assert_eq!(out["updated"], 3);
        let list = tool(
            &app,
            "list_tasks",
            json!({"space": "WRK", "priority": "high"}),
        )
        .await;
        let tasks = list["spaces"][0]["tasks"].as_array().unwrap();
        assert_eq!(tasks.len(), 3);
        assert!(
            tasks
                .iter()
                .all(|t| t["labels"].as_array().unwrap().contains(&json!("errand")))
        );
    }

    #[tokio::test]
    async fn refuses_when_the_count_differs() {
        let app = TestApp::new().await;
        seed(&app).await;
        add(&app, "Crash on save").await;
        let msg = tool_error(
            &app,
            "update_tasks",
            json!({"where": {"label": "bug"}, "expect": 1, "set": {"status": "canceled"}}),
        )
        .await;
        assert!(
            msg.starts_with("the filter matches 2 tasks (00000001, 00000004), not 1"),
            "{msg}"
        );
        assert!(msg.contains("nothing was changed"), "{msg}");
        let list = tool(&app, "list_tasks", json!({"label": "bug"})).await;
        assert_eq!(list["spaces"][0]["tasks"].as_array().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn a_failed_task_changes_none() {
        let app = TestApp::new().await;
        seed(&app).await;
        // 00000004 has no estimate, so it can't move to todo; 00000001 can't either.
        add(&app, "Crash on save").await;
        let msg = tool_error(
            &app,
            "update_tasks",
            json!({"where": {"label": "bug"}, "expect": 2, "set": {"status": "todo", "priority": "low"}}),
        )
        .await;
        assert!(msg.contains("nothing was changed"), "{msg}");
        let list = tool(&app, "list_tasks", json!({"priority": "low"})).await;
        assert!(
            list["spaces"]
                .as_array()
                .unwrap()
                .iter()
                .all(|s| s["tasks"].as_array().unwrap().is_empty()),
            "{list}"
        );
    }

    #[tokio::test]
    async fn dry_run_saves_nothing() {
        let app = TestApp::new().await;
        seed(&app).await;
        let out = tool(
            &app,
            "update_tasks",
            json!({"where": {"space": "PER"}, "expect": 1, "set": {"title": "Buy food"}, "dry_run": true}),
        )
        .await;
        assert_eq!(out["dry_run"], true);
        let per = out["tasks_by_space"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["key"] == "PER")
            .unwrap();
        assert_eq!(per["tasks"][0]["title"], "Buy food");
        let task = tool(&app, "get_task", json!({"id": "00000003"})).await;
        assert_eq!(task["title"], "Buy groceries");
    }

    #[tokio::test]
    async fn checks_its_arguments() {
        let app = TestApp::new().await;
        seed(&app).await;
        let err = |args| async { tool_error(&app, "update_tasks", args).await };
        assert!(
            err(json!({"where": {}, "expect": 0, "set": {"priority": "low"}}))
                .await
                .starts_with("expect is how many")
        );
        assert!(
            err(json!({"where": {}, "expect": 1, "set": {"id": "00000001"}}))
                .await
                .contains("takes no id")
        );
        assert!(
            err(json!({"where": {"limit": 3}, "expect": 1, "set": {"priority": "low"}}))
                .await
                .contains("no filter \"limit\"")
        );
        assert!(
            err(json!({"where": {}, "expect": 1, "set": {"colour": "red"}}))
                .await
                .starts_with("set has no argument \"colour\"")
        );
    }
}
