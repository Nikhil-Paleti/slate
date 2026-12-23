//! Tools for links between tasks: `link_tasks` and `unlink_tasks`. A task's
//! links show in `get_task`, each named by the other task's short id.

use serde_json::{Value, json};

use super::tools::{Ctx, ToolError, ToolResult};
use super::write::{in_write, show};
use crate::engine::LocalWriter;
use crate::links;
use crate::model::{Entity, LINK_KINDS};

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
                "enum": LINK_KINDS,
                "description": "blocks: from blocks to. relates: the two relate (either way round is the same link). source: from is where to came from, like a paper's note and the task it led to."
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
/// the other task's short id and title.
pub fn shape(links: &[Value]) -> Value {
    links
        .iter()
        .map(|l| json!({ "role": l["role"], "task": l["task"]["short_id"], "title": l["task"]["title"] }))
        .collect()
}

/// The two tasks an agent named: their ids, in order.
fn ends(w: &LocalWriter<'_>, args: &Value) -> Result<(String, String), ToolError> {
    let find = |field: &str| -> Result<String, ToolError> {
        let given = args[field]
            .as_str()
            .ok_or_else(|| ToolError(format!("{field} is required, e.g. 7k3m9x2q")))?;
        crate::rest::tasks::read(w.tx(), given)?
            .and_then(|t| t["id"].as_str().map(str::to_owned))
            .ok_or_else(|| ToolError(format!("no task {given:?}")))
    };
    Ok((find("from")?, find("to")?))
}

fn kind(args: &Value) -> Result<Option<&str>, ToolError> {
    match &args["kind"] {
        Value::Null => Ok(None),
        Value::String(k) if LINK_KINDS.contains(&k.as_str()) => Ok(Some(k)),
        _ => Err(ToolError("kind is blocks, relates or source".into())),
    }
}

/// `link_tasks` inside an open write: the first task's id. The same link
/// made twice is one link, with the id [`links::link_id`] gives it.
pub fn link_tasks_in(w: &mut LocalWriter<'_>, args: &Value) -> Result<String, ToolError> {
    let kind = kind(args)?
        .ok_or_else(|| ToolError("kind is required: blocks, relates or source".into()))?;
    let (from, to) = ends(w, args)?;
    if from == to {
        return Err(ToolError("a link joins two different tasks".into()));
    }
    links::save_in(w, &from, &to, kind)?;
    Ok(from)
}

/// `unlink_tasks` inside an open write: the first task's id. Removes every
/// link between the two, either way round, or only those of `kind`.
pub fn unlink_tasks_in(w: &mut LocalWriter<'_>, args: &Value) -> Result<String, ToolError> {
    let only = kind(args)?;
    let (from, to) = ends(w, args)?;
    let gone: Vec<String> = links::of_task(w.tx(), &from)?
        .into_iter()
        .filter(|l| l["task"]["id"] == to.as_str() && only.is_none_or(|k| l["kind"] == k))
        .filter_map(|l| l["id"].as_str().map(str::to_owned))
        .collect();
    if gone.is_empty() {
        return Err(ToolError("those two tasks aren't linked".into()));
    }
    for id in gone {
        w.set(Entity::Link, &id, "deleted", json!(true))?;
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
            json!([{"role": "blocks", "task": "00000003", "title": "Buy groceries"}])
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
            json!([{"role": "blocked_by", "task": "00000001", "title": "Fix login bug"}])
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
        assert!(shown.contains("source_of"), "{shown}");
    }
}
