//! Putting a task or a topic before or after another, as dragging it does
//! in the app.

use rusqlite::Connection;
use serde_json::{Map, Value, json};

use super::names::Names;
use super::tools::ToolError;
use crate::engine::LocalWriter;
use crate::model::Entity;

/// `before` and `after`, for update_task.
pub fn props() -> Map<String, Value> {
    let props = json!({
        "before": { "type": "string", "description": "Short id of a task to put this one right before, in the owner's order: on the board, and in lists among tasks as urgent and due the same day. Both need the same status (a status sent in this call counts), or the same parent." },
        "after": { "type": "string", "description": "Short id of a task to put this one right after, the same way. Give before or after, not both." }
    });
    props.as_object().cloned().unwrap_or_default()
}

/// `before` and `after`, for update_topic.
pub fn topic_props() -> Map<String, Value> {
    let props = json!({
        "before": { "type": "string", "description": "Name or id of a topic in the same space to put this one right before, in the owner's order." },
        "after": { "type": "string", "description": "Name or id of a topic to put this one right after. Give before or after, not both." }
    });
    props.as_object().cloned().unwrap_or_default()
}

/// Whether the call moves the task or topic among others.
pub fn asked(args: &Value) -> bool {
    !args["before"].is_null() || !args["after"].is_null()
}

/// The one the call names to go beside, and how many places below it: 0 for
/// before, 1 for after. `None` when it moves nothing.
fn beside(args: &Value) -> Result<Option<(&str, usize)>, ToolError> {
    match (&args["before"], &args["after"]) {
        (Value::Null, Value::Null) => Ok(None),
        (Value::String(t), Value::Null) => Ok(Some((t.as_str(), 0))),
        (Value::Null, Value::String(t)) => Ok(Some((t.as_str(), 1))),
        (Value::Null, _) | (_, Value::Null) => Err(ToolError(
            "before and after each name the one to go beside".into(),
        )),
        _ => Err(ToolError("give before or after, not both".into())),
    }
}

/// Moves `id` beside `other` in `list`, or answers false when `other` isn't
/// in it.
fn move_in(
    w: &mut LocalWriter<'_>,
    entity: Entity,
    list: &[(String, String)],
    id: &str,
    other: &str,
    below: usize,
) -> Result<bool, ToolError> {
    let mut others = list.iter().filter(|(i, _)| i != id);
    let Some(at) = others.position(|(i, _)| i == other) else {
        return Ok(false);
    };
    for (row, position) in crate::order::place_at(list, id, at + below) {
        w.set(entity, &row, "position", json!(position))?;
    }
    Ok(true)
}

/// Moves a topic among its space's others as `before` or `after` says.
pub fn place_topic_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    id: &str,
    args: &Value,
) -> Result<(), ToolError> {
    let Some((given, below)) = beside(args)? else {
        return Ok(());
    };
    let space: Option<String> =
        w.tx()
            .query_row("SELECT space_id FROM projects WHERE id = ?1", [id], |r| {
                r.get(0)
            })?;
    let other = names.project(given, space.as_deref())?;
    if other.id == id {
        return Err(ToolError(format!("{} can't go beside itself", other.name)));
    }
    let list = w
        .tx()
        .prepare_cached(
            "SELECT id, position FROM projects WHERE deleted = 0 AND space_id IS ?1
             ORDER BY position, created_at, id",
        )?
        .query_map([&space], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<Vec<(String, String)>, _>>()?;
    move_in(w, Entity::Project, &list, id, &other.id, below)?;
    Ok(())
}

/// The ids and positions `task` can move among: its siblings if it's a
/// subtask, else its space's top tasks (or notes) with its status, in the
/// order the board shows them.
fn group(c: &Connection, task: &Value) -> rusqlite::Result<Vec<(String, String)>> {
    c.prepare_cached(
        "SELECT id, position FROM tasks
         WHERE deleted = 0 AND archived_at IS NULL AND space_id IS ?1
           AND parent_id IS ?2 AND kind = ?3 AND (?2 IS NOT NULL OR status = ?4)
         ORDER BY position, (priority = 0), priority, coalesce(due, '9999'), created_at, id",
    )?
    .query_map(
        rusqlite::params![
            task["space_id"].as_str(),
            task["parent_id"].as_str(),
            task["kind"].as_str(),
            task["status"].as_str(),
        ],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?
    .collect()
}

/// Moves the task as `before` or `after` says, once its other changes are
/// written.
pub fn place_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    id: &str,
    args: &Value,
) -> Result<(), ToolError> {
    let Some((given, below)) = beside(args)? else {
        return Ok(());
    };
    let find = |c: &Connection, given: &str| -> Result<Value, ToolError> {
        names
            .find_task(c, given)?
            .ok_or_else(|| ToolError(format!("no task {given:?}")))
    };
    let (task, other) = (find(w.tx(), id)?, find(w.tx(), given)?);
    let short = |t: &Value| t["short_id"].as_str().unwrap_or_default().to_owned();
    if task["id"] == other["id"] {
        return Err(ToolError(format!(
            "{} can't go beside itself",
            short(&task)
        )));
    }
    let list = group(w.tx(), &task)?;
    let beside = other["id"].as_str().unwrap_or_default();
    if !move_in(w, Entity::Task, &list, id, beside, below)? {
        return Err(ToolError(format!(
            "{} and {} aren't in the same list: they need the same space, parent and kind, \
             and the same status unless they're subtasks",
            short(&task),
            short(&other)
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{seed, tool, tool_error};
    use crate::testutil::TestApp;
    use serde_json::{Value, json};

    async fn order(app: &TestApp, query: &str) -> Vec<String> {
        let (_, out) = app.get(&format!("/api/tasks?sort=manual&{query}")).await;
        let ids = |t: &Value| t["short_id"].as_str().unwrap().to_owned();
        out["tasks"].as_array().unwrap().iter().map(ids).collect()
    }

    #[tokio::test]
    async fn a_task_goes_before_or_after_another() {
        let app = TestApp::new().await;
        seed(&app).await;
        for title in ["Two", "Three", "Four"] {
            let new = json!({"space": "PER", "title": title});
            tool(&app, "create_task", new).await;
        }
        let q = "space=p&status=backlog";
        tool(
            &app,
            "update_task",
            json!({"id": "00000006", "before": "00000004"}),
        )
        .await;
        assert_eq!(
            order(&app, q).await,
            ["00000003", "00000006", "00000004", "00000005"]
        );
        tool(
            &app,
            "update_task",
            json!({"id": "00000003", "after": "00000004"}),
        )
        .await;
        assert_eq!(
            order(&app, q).await,
            ["00000006", "00000004", "00000003", "00000005"]
        );

        // With a change of status in the same call.
        let done = json!({"id": "00000005", "status": "done"});
        tool(&app, "update_task", done).await;
        let msg = tool_error(
            &app,
            "update_task",
            json!({"id": "00000006", "after": "00000005"}),
        )
        .await;
        assert!(msg.starts_with("00000006 and 00000005 aren't in"), "{msg}");
        let both = json!({"id": "00000006", "status": "done", "after": "00000005"});
        tool(&app, "update_task", both).await;
        let closed = order(&app, "space=p&status=done").await;
        assert_eq!(closed, ["00000005", "00000006"]);

        for (args, want) in [
            (json!({"id": "00000003", "after": "00000003"}), "itself"),
            (json!({"id": "00000003", "after": "PER-9"}), "no task"),
            (json!({"id": "00000003", "after": 2}), "each name"),
            (
                json!({"id": "00000003", "after": "00000004", "before": "00000004"}),
                "not both",
            ),
        ] {
            let msg = tool_error(&app, "update_task", args).await;
            assert!(msg.contains(want), "{want}: {msg}");
        }
    }

    #[tokio::test]
    async fn subtasks_move_among_their_siblings() {
        let app = TestApp::new().await;
        seed(&app).await;
        for title in ["Milk", "Eggs"] {
            let new = json!({"space": "PER", "title": title, "parent": "00000003"});
            tool(&app, "create_task", new).await;
        }
        let out = json!({"id": "00000005", "before": "00000004"});
        tool(&app, "update_task", out).await;
        let parent = tool(&app, "get_task", json!({"id": "00000003"})).await;
        assert_eq!(parent["children"][0]["id"], "00000005", "{parent}");
        let msg = tool_error(
            &app,
            "update_task",
            json!({"id": "00000005", "after": "00000003"}),
        )
        .await;
        assert!(msg.contains("aren't in the same list"), "{msg}");
    }
}
