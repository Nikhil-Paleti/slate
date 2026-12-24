//! Tools for links between tasks: `link_tasks` and `unlink_tasks`. A task's
//! links show in `get_task`, each named by the other task's short id.

use rusqlite::Connection;
use serde_json::{Map, Value, json};

use super::tools::{Ctx, ToolError, ToolResult};
use super::write::{in_write, show};
use crate::engine::LocalWriter;
use crate::links;
use crate::model::{LINK_KINDS, RELATIONS};

fn ends_schema(kind_required: bool) -> Value {
    let mut required = vec!["from", "to"];
    if kind_required {
        required.push("kind");
    }
    json!({
        "type": "object",
        "properties": {
            "from": { "type": "string", "description": "The first task's short id, e.g. 7k3m9x2q." },
            "to": { "type": "string", "description": "The second task's short id, e.g. 7k3m9x2q." },
            "kind": {
                "type": "string",
                "enum": RELATIONS,
                "description": "blocks: from blocks to. relates: the two are related, either way round."
            }
        },
        "required": required,
        "additionalProperties": false
    })
}

pub fn link_tasks_schema() -> Value {
    ends_schema(true)
}

pub fn unlink_tasks_schema() -> Value {
    ends_schema(false)
}

/// A task's links as an agent sees them: the role from this task's side and
/// the other task's short id, title and status.
pub fn shape(links: &[Value]) -> Value {
    links
        .iter()
        .map(|l| {
            let other = &l["task"];
            let status = other["status"].as_str().unwrap_or("note");
            json!({ "role": l["role"], "task": other["short_id"], "title": other["title"],
                    "status": status })
        })
        .collect()
}

/// Says in `out` what is in the way of an open task.
pub fn show_blockers(c: &Connection, task: &Value, out: &mut Value) -> rusqlite::Result<()> {
    let open = matches!(
        task["status"].as_str(),
        Some("backlog" | "todo" | "in_progress")
    );
    if open {
        let blockers = links::blockers(c, task["id"].as_str().unwrap_or_default())?;
        if !blockers.is_empty() {
            out["blocked_by"] = json!(blockers);
        }
    }
    Ok(())
}

/// The id of a task an agent named.
pub fn task_id(c: &Connection, given: &str) -> Result<String, ToolError> {
    crate::rest::tasks::read(c, given)?
        .and_then(|t| t["id"].as_str().map(str::to_owned))
        .ok_or_else(|| ToolError(format!("no task {given:?}")))
}

/// `create_task` and `update_task`'s arguments that connect a task.
pub fn props() -> Map<String, Value> {
    let list = |what: &str| {
        json!({ "type": "array", "items": { "type": "string" },
                "description": format!("Short ids of {what} Added to what it's connected to already; unlink_tasks takes one away.") })
    };
    let props = json!({
        "related_to": list("tasks and notes this is related to, like the parts of one piece of work."),
        "blocked_by": list("tasks that have to be done before this one."),
    });
    props.as_object().cloned().unwrap_or_default()
}

/// The ids an argument names: a list of them, or one alone.
fn named(c: &Connection, args: &Value, key: &str) -> Result<Vec<String>, ToolError> {
    let bad = || ToolError(format!("{key} is a list of short ids"));
    match &args[key] {
        Value::Null => Ok(vec![]),
        Value::String(one) => Ok(vec![task_id(c, one)?]),
        Value::Array(list) => list
            .iter()
            .map(|v| task_id(c, v.as_str().ok_or_else(bad)?))
            .collect(),
        _ => Err(bad()),
    }
}

/// Connects a task as `related_to`, `blocked_by` and the old `parent` say.
/// Whether they said anything.
pub fn connect_in(w: &mut LocalWriter<'_>, id: &str, args: &Value) -> Result<bool, ToolError> {
    let mut said = false;
    // An agent that remembers subtasks. The two may be connected already.
    for other in named(w.tx(), args, "parent")? {
        said = true;
        join(w, &other, id, "relates", true)?;
    }
    for other in named(w.tx(), args, "related_to")? {
        said = true;
        join(w, &other, id, "relates", false)?;
    }
    for other in named(w.tx(), args, "blocked_by")? {
        said = true;
        join(w, &other, id, "blocks", false)?;
    }
    Ok(said)
}

fn join(
    w: &mut LocalWriter<'_>,
    from: &str,
    to: &str,
    kind: &str,
    unless_connected: bool,
) -> Result<(), ToolError> {
    if from == to {
        return Err(ToolError("a link joins two different tasks".into()));
    }
    if !unless_connected || !links::connected(w.tx(), from, to)? {
        links::save_in(w, from, to, kind)?;
    }
    Ok(())
}

/// What an answer says to an agent that gave a `parent`.
pub fn say_related(args: &Value, out: &mut Value) {
    if args["parent"].is_string() {
        out["note"] = json!(
            "slate has no subtasks now, so this task is related to the one given as parent. Use related_to."
        );
    }
}

/// The two tasks an agent named: their ids, in order.
fn ends(w: &LocalWriter<'_>, args: &Value) -> Result<(String, String), ToolError> {
    let find = |field: &str| -> Result<String, ToolError> {
        let given = args[field]
            .as_str()
            .ok_or_else(|| ToolError(format!("{field} is required, e.g. 7k3m9x2q")))?;
        task_id(w.tx(), given)
    };
    Ok((find("from")?, find("to")?))
}

/// The kind an agent named. One that learned `source` before still can.
fn kind(args: &Value) -> Result<Option<&str>, ToolError> {
    match &args["kind"] {
        Value::Null => Ok(None),
        Value::String(k) if LINK_KINDS.contains(&k.as_str()) => Ok(Some(k)),
        _ => Err(ToolError("kind is blocks or relates".into())),
    }
}

/// `link_tasks` inside an open write: the first task's id.
pub fn link_tasks_in(w: &mut LocalWriter<'_>, args: &Value) -> Result<String, ToolError> {
    let kind =
        kind(args)?.ok_or_else(|| ToolError("kind is required: blocks or relates".into()))?;
    let (from, to) = ends(w, args)?;
    if from == to {
        return Err(ToolError("a link joins two different tasks".into()));
    }
    links::save_in(w, &from, &to, kind)?;
    Ok(from)
}

/// `unlink_tasks` inside an open write: the first task's id.
pub fn unlink_tasks_in(w: &mut LocalWriter<'_>, args: &Value) -> Result<String, ToolError> {
    let only = kind(args)?;
    let (from, to) = ends(w, args)?;
    if !links::remove_in(w, &from, &to, only)? {
        return Err(ToolError("those two tasks aren't linked".into()));
    }
    Ok(from)
}

/// `link_tasks`.
pub async fn link_tasks(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let id = in_write(ctx, move |w, _| link_tasks_in(w, &args)).await?;
    show(ctx, id).await
}

/// `unlink_tasks`.
pub async fn unlink_tasks(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let id = in_write(ctx, move |w, _| unlink_tasks_in(w, &args)).await?;
    show(ctx, id).await
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{seed, tool, tool_error};
    use crate::testutil::TestApp;
    use serde_json::json;

    #[tokio::test]
    async fn link_show_and_unlink() {
        let app = TestApp::new().await;
        seed(&app).await;
        let out = tool(
            &app,
            "link_tasks",
            json!({"from": "00000001", "to": "00000003", "kind": "blocks"}),
        )
        .await;
        assert_eq!(out["id"], "00000001");
        assert_eq!(
            out["links"],
            json!([{"role": "blocks", "task": "00000003", "title": "Buy groceries", "status": "backlog"}])
        );
        // The same link again is still one link.
        tool(
            &app,
            "link_tasks",
            json!({"from": "00000001", "to": "00000003", "kind": "blocks"}),
        )
        .await;
        let out = tool(&app, "get_task", json!({"id": "00000003"})).await;
        assert_eq!(
            out["links"],
            json!([{"role": "blocked_by", "task": "00000001", "title": "Fix login bug", "status": "backlog"}])
        );

        let e = tool_error(
            &app,
            "link_tasks",
            json!({"from": "00000001", "to": "00000001", "kind": "relates"}),
        )
        .await;
        assert!(e.contains("two different tasks"), "{e}");
        let e = tool_error(
            &app,
            "link_tasks",
            json!({"from": "00000001", "to": "00000003"}),
        )
        .await;
        assert!(e.contains("kind is required"), "{e}");

        let out = tool(
            &app,
            "unlink_tasks",
            json!({"from": "00000003", "to": "00000001"}),
        )
        .await;
        assert!(out.get("links").is_none(), "{out}");
        let e = tool_error(
            &app,
            "unlink_tasks",
            json!({"from": "00000003", "to": "00000001"}),
        )
        .await;
        assert!(e.contains("aren't linked"), "{e}");
    }

    #[tokio::test]
    async fn links_work_in_a_batch() {
        let app = TestApp::new().await;
        seed(&app).await;
        let out = tool(
            &app,
            "batch",
            json!({"steps": [
                {"tool": "create_task", "args": {"title": "Read the paper"}, "as": "read"},
                {"tool": "link_tasks", "args": {"from": "@read", "to": "00000003", "kind": "source"}}
            ]}),
        )
        .await;
        let shown = out.to_string();
        assert!(shown.contains("\"relates\""), "{shown}");
    }
}
