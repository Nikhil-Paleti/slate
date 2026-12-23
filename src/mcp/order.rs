//! Putting a task before or after another, as dragging it does in the app.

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

/// Whether the call moves the task among others.
pub fn asked(args: &Value) -> bool {
    !args["before"].is_null() || !args["after"].is_null()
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
    let (given, below) = match (&args["before"], &args["after"]) {
        (Value::Null, Value::Null) => return Ok(()),
        (Value::String(t), Value::Null) => (t, 0),
        (Value::Null, Value::String(t)) => (t, 1),
        (Value::Null, _) | (_, Value::Null) => {
            return Err(ToolError(
                "before and after each take a task's short id".into(),
            ));
        }
        _ => return Err(ToolError("give before or after, not both".into())),
    };
    let find = |c: &Connection, given: &str| -> Result<Value, ToolError> {
        names
            .find_task(c, given)?
            .ok_or_else(|| ToolError(format!("no task {given:?}")))
    };
    let (task, other) = (find(w.tx(), id)?, find(w.tx(), given)?);
    let short = |t: &Value| t["identifier"].as_str().unwrap_or_default().to_owned();
    if task["id"] == other["id"] {
        return Err(ToolError(format!(
            "{} can't go beside itself",
            short(&task)
        )));
    }
    let mut list = group(w.tx(), &task)?;
    list.retain(|(i, _)| i != id);
    let Some(at) = list
        .iter()
        .position(|(i, _)| other["id"].as_str() == Some(i.as_str()))
    else {
        return Err(ToolError(format!(
            "{} and {} aren't in the same list: they need the same space, parent and kind, \
             and the same status unless they're subtasks",
            short(&task),
            short(&other)
        )));
    };
    for (task, position) in crate::order::place_at(&list, id, at + below) {
        w.set(Entity::Task, &task, "position", json!(position))?;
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
        let ids = |t: &Value| t["identifier"].as_str().unwrap().to_owned();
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
            json!({"id": "PER-4", "before": "PER-2"}),
        )
        .await;
        assert_eq!(order(&app, q).await, ["PER-1", "PER-4", "PER-2", "PER-3"]);
        tool(
            &app,
            "update_task",
            json!({"id": "PER-1", "after": "per-2"}),
        )
        .await;
        assert_eq!(order(&app, q).await, ["PER-4", "PER-2", "PER-1", "PER-3"]);

        // With a change of status in the same call.
        let done = json!({"id": "PER-3", "status": "done"});
        tool(&app, "update_task", done).await;
        let msg = tool_error(
            &app,
            "update_task",
            json!({"id": "PER-4", "after": "PER-3"}),
        )
        .await;
        assert!(msg.starts_with("PER-4 and PER-3 aren't in"), "{msg}");
        let both = json!({"id": "PER-4", "status": "done", "after": "PER-3"});
        tool(&app, "update_task", both).await;
        let closed = order(&app, "space=p&status=done").await;
        assert_eq!(closed, ["PER-3", "PER-4"]);

        for (args, want) in [
            (json!({"id": "PER-1", "after": "PER-1"}), "itself"),
            (json!({"id": "PER-1", "after": "PER-9"}), "no task"),
            (json!({"id": "PER-1", "after": 2}), "short id"),
            (
                json!({"id": "PER-1", "after": "PER-2", "before": "PER-2"}),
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
            let new = json!({"space": "PER", "title": title, "parent": "PER-1"});
            tool(&app, "create_task", new).await;
        }
        let out = json!({"id": "PER-3", "before": "PER-2"});
        tool(&app, "update_task", out).await;
        let parent = tool(&app, "get_task", json!({"id": "PER-1"})).await;
        assert_eq!(parent["children"][0]["id"], "PER-3", "{parent}");
        let msg = tool_error(
            &app,
            "update_task",
            json!({"id": "PER-3", "after": "PER-1"}),
        )
        .await;
        assert!(msg.contains("aren't in the same list"), "{msg}");
    }
}
