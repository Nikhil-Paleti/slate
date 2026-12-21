//! Tools for links between tasks: `link_tasks` and `unlink_tasks`. A task's
//! links show in `get_task`, each named by the other task's short id.

use serde_json::{Value, json};

use super::names::Names;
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
            "from": { "type": "string", "description": "The first task's short id, e.g. PER-9." },
            "to": { "type": "string", "description": "The second task's short id, e.g. PER-17." },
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
/// the other task's short id and title, leaving out tasks it may not see.
pub fn shape(names: &Names, links: &[Value]) -> Value {
    links
        .iter()
        .filter(|l| {
            l["task"]["space_id"]
                .as_str()
                .is_some_and(|s| names.space_key(s).is_some())
        })
        .map(|l| json!({ "role": l["role"], "task": l["task"]["identifier"], "title": l["task"]["title"] }))
        .collect()
}

/// The two tasks an agent named: their ids, in order.
fn ends(w: &LocalWriter<'_>, names: &Names, args: &Value) -> Result<(String, String), ToolError> {
    let find = |field: &str| -> Result<String, ToolError> {
        let given = args[field]
            .as_str()
            .ok_or_else(|| ToolError(format!("{field} is required, e.g. PER-12")))?;
        names
            .find_task(w.tx(), given)?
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
/// made twice is one link.
pub fn link_tasks_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<String, ToolError> {
    let kind = kind(args)?
        .ok_or_else(|| ToolError("kind is required: blocks, relates or source".into()))?;
    let (from, to) = ends(w, names, args)?;
    if from == to {
        return Err(ToolError("a link joins two different tasks".into()));
    }
    if links::existing(w.tx(), &from, &to, kind)?.is_none() {
        let id = uuid::Uuid::now_v7().to_string();
        w.set(Entity::Link, &id, "from_id", json!(from))?;
        w.set(Entity::Link, &id, "to_id", json!(to))?;
        w.set(Entity::Link, &id, "kind", json!(kind))?;
        w.set(Entity::Link, &id, "deleted", json!(false))?;
    }
    Ok(from)
}

/// `unlink_tasks` inside an open write: the first task's id. Removes every
/// link between the two, either way round, or only those of `kind`.
pub fn unlink_tasks_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<String, ToolError> {
    let only = kind(args)?;
    let (from, to) = ends(w, names, args)?;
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
    let id = in_write(ctx, move |w, names| link_tasks_in(w, names, &args)).await?;
    show(ctx, id).await
}

/// `unlink_tasks`.
pub async fn unlink_tasks(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let id = in_write(ctx, move |w, names| unlink_tasks_in(w, names, &args)).await?;
    show(ctx, id).await
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{seed, tool, tool_as, tool_error};
    use crate::testutil::TestApp;
    use serde_json::{Value, json};

    #[tokio::test]
    async fn link_show_and_unlink() {
        let app = TestApp::new().await;
        seed(&app).await;
        let out = tool(
            &app,
            "link_tasks",
            json!({"from": "WRK-1", "to": "PER-1", "kind": "blocks"}),
        )
        .await;
        assert_eq!(out["id"], "WRK-1");
        assert_eq!(
            out["links"],
            json!([{"role": "blocks", "task": "PER-1", "title": "Buy groceries"}])
        );
        // The same link again is still one link.
        tool(
            &app,
            "link_tasks",
            json!({"from": "WRK-1", "to": "PER-1", "kind": "blocks"}),
        )
        .await;
        let out = tool(&app, "get_task", json!({"id": "PER-1"})).await;
        assert_eq!(
            out["links"],
            json!([{"role": "blocked_by", "task": "WRK-1", "title": "Fix login bug"}])
        );

        let e = tool_error(
            &app,
            "link_tasks",
            json!({"from": "WRK-1", "to": "WRK-1", "kind": "relates"}),
        )
        .await;
        assert!(e.contains("two different tasks"), "{e}");
        let e = tool_error(&app, "link_tasks", json!({"from": "WRK-1", "to": "PER-1"})).await;
        assert!(e.contains("kind is required"), "{e}");

        let out = tool(
            &app,
            "unlink_tasks",
            json!({"from": "PER-1", "to": "WRK-1"}),
        )
        .await;
        assert!(out.get("links").is_none(), "{out}");
        let e = tool_error(
            &app,
            "unlink_tasks",
            json!({"from": "PER-1", "to": "WRK-1"}),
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
                {"tool": "create_task", "args": {"space": "PER", "title": "Read the paper"}, "as": "read"},
                {"tool": "link_tasks", "args": {"from": "@read", "to": "PER-1", "kind": "source"}}
            ]}),
        )
        .await;
        let shown = out.to_string();
        assert!(shown.contains("source_of"), "{shown}");
    }

    #[tokio::test]
    async fn limited_agents_dont_see_links_to_other_spaces() {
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
        let r = tool_as(
            &app,
            "Claude",
            "link_tasks",
            json!({"from": "WRK-1", "to": "PER-1", "kind": "relates"}),
        )
        .await;
        assert_eq!(r["isError"], false, "{r}");
        let r = tool_as(&app, "n8n", "get_task", json!({"id": "PER-1"})).await;
        assert!(
            text(&r).get("links").is_none(),
            "the Work task stays hidden: {r}"
        );
        let r = tool_as(
            &app,
            "n8n",
            "link_tasks",
            json!({"from": "PER-1", "to": "WRK-1", "kind": "relates"}),
        )
        .await;
        assert_eq!(r["isError"], true, "{r}");
    }
}
