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
        "before": { "type": "string", "description": "Name or id of a topic to put this one right before, in the owner's order." },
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

/// Moves a topic among the others as `before` or `after` says.
pub fn place_topic_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    id: &str,
    args: &Value,
) -> Result<(), ToolError> {
    let Some((given, below)) = beside(args)? else {
        return Ok(());
    };
    let other = names.topic(given)?;
    if other.id == id {
        return Err(ToolError(format!("{} can't go beside itself", other.name)));
    }
    // Only those the caller may see: the rest keep the places they have.
    let mut list = w
        .tx()
        .prepare_cached(
            "SELECT id, position FROM topics WHERE deleted = 0 ORDER BY position, created_at, id",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<Vec<(String, String)>, _>>()?;
    list.retain(|(id, _)| !names.limited || names.topic_name(id).is_some());
    move_in(w, Entity::Topic, &list, id, &other.id, below)?;
    Ok(())
}

/// The ids and positions `task` can move among: its siblings if it's a
/// subtask, else the top tasks (or notes) with its status, in the
/// order the board shows them. Those the caller can't see are left out, and
/// keep the places they have.
fn group(c: &Connection, names: &Names, task: &Value) -> rusqlite::Result<Vec<(String, String)>> {
    c.prepare_cached(&format!(
        "SELECT id, position FROM tasks
         WHERE deleted = 0 AND archived_at IS NULL
           AND parent_id IS ?1 AND (?1 IS NOT NULL OR status IS ?2)
           AND (?3 IS NULL OR {})
         ORDER BY position, (priority = 0), priority, coalesce(due, '9999'), created_at, id",
        crate::space_items::task_in_any("tasks", "?3")
    ))?
    .query_map(
        rusqlite::params![
            task["parent_id"].as_str(),
            task["status"].as_str(),
            names.only().map(|o| json!(o).to_string())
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
    let list = group(w.tx(), names, &task)?;
    let beside = other["id"].as_str().unwrap_or_default();
    if !move_in(w, Entity::Task, &list, id, beside, below)? {
        return Err(ToolError(format!(
            "{} and {} aren't in the same list: they need the same parent, \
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
        let (_, out) = app.get(&format!("/api/v2/tasks?sort=manual&{query}")).await;
        let ids = |t: &Value| t["short_id"].as_str().unwrap().to_owned();
        out["tasks"].as_array().unwrap().iter().map(ids).collect()
    }

    #[tokio::test]
    async fn a_task_goes_before_or_after_another() {
        let app = TestApp::new().await;
        seed(&app).await;
        for title in ["Two", "Three", "Four"] {
            let new = json!({"title": title, "spaces": ["Personal"]});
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
            let new = json!({"title": title, "parent": "00000003"});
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

    /// An agent limited to Personal and Garage, beside Work's.
    #[tokio::test]
    async fn a_limited_agent_moves_and_opens_only_what_it_sees() {
        let mut app = TestApp::with_proxy().await;
        let limits: crate::mcp::AgentSpaces = "n8n=Personal,Garage;Claude=*".parse().unwrap();
        app.router = app.router.layer(axum::Extension(limits));
        seed(&app).await;
        let call = async |agent: &str, tool: &str, args: Value| -> Value {
            let r = crate::mcp::test::tool_as(&app, agent, tool, args).await;
            assert_eq!(r["isError"], false, "{tool}: {r}");
            serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap()
        };
        let positions = async |of: &'static str| -> Vec<String> {
            let sql = format!("SELECT position FROM {of} ORDER BY id");
            let read = move |c: &mut rusqlite::Connection| {
                let mut stmt = c.prepare(&sql)?;
                let rows = stmt.query_map([], |r| r.get(0))?;
                Ok(rows.collect::<Result<_, _>>()?)
            };
            app.engine.db.call(read).await.unwrap()
        };

        // Work's tasks and topics have no position yet, and still don't.
        for title in ["Eggs", "Milk"] {
            call("n8n", "create_task", json!({"title": title})).await;
        }
        let args = json!({"id": "00000005", "before": "00000004"});
        call("n8n", "update_task", args).await;
        let hidden = positions("tasks WHERE id IN ('a', 'b')").await;
        assert_eq!(hidden, ["", ""]);
        let was = positions("topics WHERE id = 'launch'").await;
        for name in ["One", "Two"] {
            call("n8n", "create_topic", json!({"name": name})).await;
        }
        call(
            "n8n",
            "update_topic",
            json!({"topic": "Two", "before": "One"}),
        )
        .await;
        assert_eq!(positions("topics WHERE id = 'launch'").await, was);

        // A topic of a closed space of Work's and a closed one of its own.
        for name in ["Office", "Garage"] {
            call(
                "Claude",
                "create_space",
                json!({"name": name, "state": "closed"}),
            )
            .await;
        }
        let args = json!({"name": "Shelves", "spaces": ["Office", "Garage"]});
        call("Claude", "create_topic", args).await;
        let args = json!({"title": "Measure", "topic": "Shelves"});
        let task = call("n8n", "create_task", args).await;
        assert_eq!(task["reopened"], json!(["Garage"]), "{task}");
        let closed = call("Claude", "list_spaces", json!({"state": "closed"})).await;
        assert_eq!(closed["spaces"][0]["name"], "Office", "{closed}");
        // The owner's own agents still open the main one.
        call(
            "Claude",
            "update_space",
            json!({"space": "Garage", "state": "closed"}),
        )
        .await;
        let args = json!({"title": "Buy wood", "topic": "Shelves"});
        let task = call("Claude", "create_task", args).await;
        assert_eq!(task["reopened"], json!(["Office"]), "{task}");
    }
}
