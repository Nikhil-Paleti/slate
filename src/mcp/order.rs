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
        "before": { "type": "string", "description": "Short id of a task to put this one right before, in the owner's order: on the board, and in lists among tasks as urgent and due the same day. Both need the same status (a status sent in this call counts)." },
        "after": { "type": "string", "description": "Short id of a task to put this one right after, the same way. Give before or after, not both." },
        "notes_before": { "type": "string", "description": "For a note: short id of another note to put it right before on the Notes page, which shows every note in one list in its own order. That order leaves the one in each topic alone." },
        "notes_after": { "type": "string", "description": "For a note: short id of another note to put it right after on the Notes page. Give notes_before or notes_after, not both." }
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
    ["before", "after", "notes_before", "notes_after"]
        .iter()
        .any(|k| !args[*k].is_null())
}

/// The one the call names to go beside, and how many places below it: 0 for
/// before, 1 for after. `None` when it moves nothing.
fn beside(args: &Value) -> Result<Option<(&str, usize)>, ToolError> {
    beside_by(args, "before", "after")
}

/// [`beside`], with the two arguments' names.
fn beside_by<'a>(
    args: &'a Value,
    before: &str,
    after: &str,
) -> Result<Option<(&'a str, usize)>, ToolError> {
    match (&args[before], &args[after]) {
        (Value::Null, Value::Null) => Ok(None),
        (Value::String(t), Value::Null) => Ok(Some((t.as_str(), 0))),
        (Value::Null, Value::String(t)) => Ok(Some((t.as_str(), 1))),
        (Value::Null, _) | (_, Value::Null) => Err(ToolError(format!(
            "{before} and {after} each name the one to go beside"
        ))),
        _ => Err(ToolError(format!("give {before} or {after}, not both"))),
    }
}

/// Moves `id` beside `other` in `list`, or answers false when `other` isn't
/// in it.
fn move_in(
    w: &mut LocalWriter<'_>,
    entity: Entity,
    field: &str,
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
        w.set(entity, &row, field, json!(position))?;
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
    let list = w
        .tx()
        .prepare_cached(
            "SELECT id, position FROM topics WHERE deleted = 0 ORDER BY position, created_at, id",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<Vec<(String, String)>, _>>()?;
    move_in(w, Entity::Topic, "position", &list, id, &other.id, below)?;
    Ok(())
}

/// The ids and positions `task` can move among: the tasks (or notes)
/// with its status, in the order the board shows them.
fn group(c: &Connection, task: &Value) -> rusqlite::Result<Vec<(String, String)>> {
    c.prepare_cached(
        "SELECT id, position FROM tasks
         WHERE deleted = 0 AND archived_at IS NULL
           AND status IS ?1
         ORDER BY position, (priority = 0), priority, coalesce(due, '9999'), created_at, id",
    )?
    .query_map([task["status"].as_str()], |r| Ok((r.get(0)?, r.get(1)?)))?
    .collect()
}

/// Moves the task as `before` or `after` says, once its other changes are
/// written.
pub fn place_in(w: &mut LocalWriter<'_>, id: &str, args: &Value) -> Result<(), ToolError> {
    let find = |c: &Connection, given: &str| -> Result<Value, ToolError> {
        crate::rest::tasks::read(c, given)?.ok_or_else(|| ToolError(format!("no task {given:?}")))
    };
    let Some((given, below)) = beside(args)? else {
        if beside_by(args, "notes_before", "notes_after")?.is_some() {
            place_note_in(w, &find(w.tx(), id)?, args)?;
        }
        return Ok(());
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
    if !move_in(w, Entity::Task, "position", &list, id, beside, below)? {
        return Err(ToolError(format!(
            "{} and {} aren't in the same list: they need the same status",
            short(&task),
            short(&other)
        )));
    }
    place_note_in(w, &task, args)
}

/// Every note that shows on the Notes page, in its order there: by
/// `notes_position`, the ones never moved there first, newest first.
fn notes(c: &Connection) -> rusqlite::Result<Vec<(String, String)>> {
    c.prepare_cached(&format!(
        "SELECT i.id, i.notes_position FROM tasks i
         WHERE i.deleted = 0 AND i.status IS NULL AND NOT {}
         ORDER BY i.notes_position, i.created_at DESC, i.rowid DESC",
        crate::archive::task_sql("i"),
    ))?
    .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
    .collect()
}

/// Moves a note on the Notes page as `notes_before` or `notes_after` says.
fn place_note_in(w: &mut LocalWriter<'_>, task: &Value, args: &Value) -> Result<(), ToolError> {
    let Some((given, below)) = beside_by(args, "notes_before", "notes_after")? else {
        return Ok(());
    };
    let other = crate::rest::tasks::read(w.tx(), given)?
        .ok_or_else(|| ToolError(format!("no note {given:?}")))?;
    let short = |t: &Value| t["short_id"].as_str().unwrap_or_default().to_owned();
    let id = task["id"].as_str().unwrap_or_default();
    if task["id"] == other["id"] {
        return Err(ToolError(format!("{} can't go beside itself", short(task))));
    }
    let list = notes(w.tx())?;
    let on_page = |t: &Value| list.iter().any(|(i, _)| t["id"] == i.as_str());
    for t in [task, &other] {
        if !on_page(t) {
            return Err(ToolError(format!(
                "{} isn't on the Notes page: only notes that aren't archived are",
                short(t)
            )));
        }
    }
    let beside = other["id"].as_str().unwrap_or_default();
    move_in(w, Entity::Task, "notes_position", &list, id, beside, below)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{seed, tool, tool_error};
    use crate::testutil::TestApp;
    use serde_json::{Value, json};

    async fn order(app: &TestApp, query: &str) -> Vec<String> {
        order_by(app, &format!("sort=manual&{query}")).await
    }

    async fn order_by(app: &TestApp, query: &str) -> Vec<String> {
        let (_, out) = app.get(&format!("/api/v2/tasks?{query}")).await;
        let ids = |t: &Value| t["short_id"].as_str().unwrap().to_owned();
        out["tasks"].as_array().unwrap().iter().map(ids).collect()
    }

    #[tokio::test]
    async fn a_note_moves_on_the_notes_page_alone() {
        let app = TestApp::new().await;
        seed(&app).await;
        let mut ids = Vec::new();
        for (title, space) in [
            ("Link", "Personal"),
            ("Idea", "Work"),
            ("Course", "Personal"),
        ] {
            let new = json!({"title": title, "status": "none", "spaces": [space]});
            let made = tool(&app, "create_task", new).await;
            ids.push(made["id"].as_str().unwrap().to_owned());
        }
        let [link, idea, course] = [ids[0].as_str(), ids[1].as_str(), ids[2].as_str()];
        let notes = || order_by(&app, "notes=only&sort=notes");
        // Never moved there: newest first, whatever their space.
        assert_eq!(notes().await, [course, idea, link]);
        let personal = order(&app, "space=p&notes=only").await;

        tool(
            &app,
            "update_task",
            json!({"id": link, "notes_before": course}),
        )
        .await;
        assert_eq!(notes().await, [link, course, idea]);
        tool(
            &app,
            "update_task",
            json!({"id": course, "notes_after": idea}),
        )
        .await;
        assert_eq!(notes().await, [link, idea, course]);
        // A topic's or space's own order stays as it was.
        assert_eq!(order(&app, "space=p&notes=only").await, personal);

        let task = json!({"title": "Work", "spaces": ["Work"]});
        let task = tool(&app, "create_task", task).await["id"].clone();
        for (args, want) in [
            (json!({"id": link, "notes_after": link}), "itself"),
            (
                json!({"id": link, "notes_after": task}),
                "isn't on the Notes page",
            ),
            (
                json!({"id": link, "notes_after": idea, "notes_before": idea}),
                "not both",
            ),
        ] {
            let msg = tool_error(&app, "update_task", args).await;
            assert!(msg.contains(want), "{msg}");
        }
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
}
