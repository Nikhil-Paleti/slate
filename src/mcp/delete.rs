//! Tools that delete things and bring them back. A delete only hides: the
//! row stays, so the same tool with `restore` undoes it, as the web app's
//! Undo does.

use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};

use super::names::Names;
use super::tools::{Ctx, ToolError, ToolResult};
use super::write::{in_write, show};
use crate::engine::LocalWriter;
use crate::model::Entity;
use crate::rest::{self, Fields};

pub fn delete_task_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "id": { "type": "string", "description": "Short id of the task or note, e.g. 7k3m9x2q." },
            "restore": { "type": "boolean", "description": "true brings a deleted one back as it was, by the short id it had. Default false." }
        },
        "required": ["id"],
        "additionalProperties": false
    })
}

pub fn delete_topic_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "topic": { "type": "string", "description": "The topic's name or id." },
            "space": { "type": "string", "description": "Space key, only needed if two topics share the name." },
            "restore": { "type": "boolean", "description": "true brings a deleted one back with its tasks still in it. Default false." }
        },
        "required": ["topic"],
        "additionalProperties": false
    })
}

pub fn delete_habit_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "habit": { "type": "string", "description": "The habit's name (or the start of it) or id. To restore one, its whole name or id." },
            "restore": { "type": "boolean", "description": "true brings a deleted one back with its check-ins. Default false." }
        },
        "required": ["habit"],
        "additionalProperties": false
    })
}

pub fn delete_frame_schema() -> Value {
    let mut props = super::canvas::home_props("it's on");
    props.insert(
        "frame".into(),
        json!({ "type": "string", "description": "The frame's name or its id (see get_canvas)." }),
    );
    props.insert("restore".into(), json!({ "type": "boolean", "description": "true draws a removed one again where it was. Default false." }));
    json!({ "type": "object", "properties": props, "required": ["frame"],
            "additionalProperties": false })
}

/// Whether the call asks to bring something back instead of deleting it.
fn restoring(args: &Value) -> Result<bool, ToolError> {
    match &args["restore"] {
        Value::Null => Ok(false),
        Value::Bool(b) => Ok(*b),
        _ => Err(ToolError("restore must be true or false".into())),
    }
}

/// Deletes the row, or brings it back.
fn set_deleted(
    w: &mut LocalWriter<'_>,
    entity: Entity,
    id: &str,
    deleted: bool,
) -> Result<(), ToolError> {
    let mut f = Fields::new();
    f.insert("deleted".into(), json!(deleted));
    Ok(rest::update_in(w, entity, id, f)?)
}

/// The deleted task that had this short id or id, in a space the caller
/// may see.
fn deleted_task(c: &Connection, names: &Names, given: &str) -> rusqlite::Result<Option<String>> {
    let Some(id) = crate::ids::find(c, given)? else {
        return Ok(None);
    };
    let found: Option<(String, String)> = c
        .query_row(
            "SELECT t.id, t.space_id FROM tasks t JOIN spaces s ON s.id = t.space_id
             WHERE t.deleted = 1 AND s.deleted = 0 AND t.id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    Ok(found
        .filter(|(_, space)| names.space_key(space).is_some())
        .map(|(id, _)| id))
}

/// `delete_task`.
pub async fn delete_task(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let restore = restoring(&args)?;
    let given = args["id"].as_str().unwrap_or_default().trim().to_owned();
    if given.is_empty() {
        return Err(ToolError("id is required, e.g. 7k3m9x2q".into()));
    }
    let (id, gone) = in_write(ctx, move |w, names| {
        let live = names.find_task(w.tx(), &given)?;
        if restore {
            return match deleted_task(w.tx(), names, &given)? {
                Some(id) => {
                    set_deleted(w, Entity::Task, &id, false)?;
                    Ok((id, None))
                }
                None if live.is_some() => Err(ToolError(format!("{given} isn't deleted"))),
                None => Err(ToolError(format!("no deleted task {given:?}"))),
            };
        }
        let task = live.ok_or_else(|| ToolError(format!("no task {given:?}")))?;
        let id = task["id"].as_str().unwrap_or_default().to_owned();
        set_deleted(w, Entity::Task, &id, true)?;
        let gone = json!({ "deleted": task["short_id"], "title": task["title"] });
        Ok((id, Some(gone)))
    })
    .await?;
    match gone {
        Some(gone) => Ok(gone),
        None => show(ctx, id).await,
    }
}

/// The deleted topic or habit with this name or id in a space the caller may
/// see: the last one deleted, if several had the name.
fn deleted_named(
    c: &Connection,
    names: &Names,
    entity: Entity,
    given: &str,
    space: Option<&str>,
) -> rusqlite::Result<Option<String>> {
    let rows: Vec<(String, String)> = c
        .prepare_cached(&format!(
            "SELECT p.id, p.space_id FROM {} p JOIN spaces s ON s.id = p.space_id
             WHERE p.deleted = 1 AND s.deleted = 0 AND (?2 IS NULL OR p.space_id = ?2)
               AND (p.id = ?1 OR lower(p.name) = lower(?1))
             ORDER BY p.updated_at DESC, p.id",
            entity.table()
        ))?
        .query_map(rusqlite::params![given, space], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows
        .into_iter()
        .find(|(_, space)| names.space_key(space).is_some())
        .map(|(id, _)| id))
}

/// `delete_topic`.
pub async fn delete_topic(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let restore = restoring(&args)?;
    let given = args["topic"].as_str().unwrap_or_default().trim().to_owned();
    if given.is_empty() {
        return Err(ToolError("topic is required: its name or id".into()));
    }
    in_write(ctx, move |w, names| {
        let space = match args["space"].as_str() {
            Some(s) => Some(names.space(s)?.id.clone()),
            None => None,
        };
        if restore {
            let id = deleted_named(w.tx(), names, Entity::Project, &given, space.as_deref())?
                .ok_or_else(|| ToolError(format!("no deleted topic {given:?}")))?;
            set_deleted(w, Entity::Project, &id, false)?;
            return Ok(super::projects::project_view(w.tx(), &id)?);
        }
        let topic = names.project(&given, space.as_deref())?;
        set_deleted(w, Entity::Project, &topic.id, true)?;
        Ok(json!({ "deleted": topic.name, "id": topic.id }))
    })
    .await
}

/// `delete_habit`.
pub async fn delete_habit(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let restore = restoring(&args)?;
    let given = args["habit"].as_str().unwrap_or_default().trim().to_owned();
    if given.is_empty() {
        return Err(ToolError("habit is required: its name or id".into()));
    }
    in_write(ctx, move |w, names| {
        if restore {
            let id = deleted_named(w.tx(), names, Entity::Habit, &given, None)?
                .ok_or_else(|| ToolError(format!("no deleted habit {given:?}")))?;
            set_deleted(w, Entity::Habit, &id, false)?;
            return super::habits::new_habit_view(w.tx(), &id);
        }
        let today = crate::habits::server_today();
        let habit = super::habits::find(w.tx(), names, &given, today)?;
        let id = habit["id"].as_str().unwrap_or_default();
        set_deleted(w, Entity::Habit, id, true)?;
        Ok(json!({ "deleted": habit["name"], "id": id }))
    })
    .await
}

/// `delete_frame`: answers with the canvas as it is without it, or with it
/// again.
pub async fn delete_frame(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let restore = restoring(&args)?;
    let given = args["frame"].as_str().unwrap_or_default().trim().to_owned();
    if given.is_empty() {
        return Err(ToolError("frame is required: its name or id".into()));
    }
    let (home, name) = in_write(ctx, move |w, names| {
        let (home, name) = super::canvas::home(w.tx(), names, &args)?;
        let canvas = home.canvas_id();
        let id = if restore {
            w.tx()
                .query_row(
                    "SELECT id FROM frames WHERE canvas_id = ?1 AND deleted = 1
                       AND (id = ?2 OR lower(name) = lower(?2))
                     ORDER BY updated_at DESC, id LIMIT 1",
                    [&canvas, &given],
                    |r| r.get::<_, String>(0),
                )
                .optional()?
                .ok_or_else(|| {
                    ToolError(format!("no removed frame {given:?} on {name}'s canvas"))
                })?
        } else {
            let frames = crate::canvas::frames(w.tx(), &canvas)?;
            super::canvas::find_frame(&frames, &given, &name)?
                .id
                .clone()
        };
        set_deleted(w, Entity::Frame, &id, !restore)?;
        Ok((home, name))
    })
    .await?;
    super::canvas::show(ctx, home, name).await
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{seed, tool, tool_as, tool_error};
    use crate::testutil::TestApp;
    use serde_json::json;

    #[tokio::test]
    async fn a_deleted_topic_comes_back_with_its_tasks() {
        let app = TestApp::new().await;
        seed(&app).await;
        let out = tool(&app, "delete_topic", json!({"topic": "launch"})).await;
        assert_eq!(out, json!({"deleted": "Launch", "id": "launch"}));
        let task = tool(&app, "get_task", json!({"id": "00000001"})).await;
        assert_eq!(task["title"], "Fix login bug", "its tasks stay");
        let msg = tool_error(&app, "delete_topic", json!({"topic": "launch"})).await;
        assert!(msg.starts_with("no topic"), "{msg}");
        let restore = json!({"topic": "LAUNCH", "restore": true});
        let back = tool(&app, "delete_topic", restore.clone()).await;
        assert_eq!(
            (&back["name"], &back["total"]),
            (&json!("Launch"), &json!(2))
        );
        let msg = tool_error(&app, "delete_topic", restore).await;
        assert_eq!(msg, "no deleted topic \"LAUNCH\"");
    }

    #[tokio::test]
    async fn a_deleted_task_comes_back_as_it_was() {
        let app = TestApp::new().await;
        seed(&app).await;
        let before = tool(&app, "get_task", json!({"id": "00000001"})).await;
        let out = tool(&app, "delete_task", json!({"id": "00000001"})).await;
        assert_eq!(
            out,
            json!({"deleted": "00000001", "title": "Fix login bug"})
        );
        for args in [json!({"id": "00000001"}), json!({"id": "nope"})] {
            let msg = tool_error(&app, "delete_task", args).await;
            assert!(msg.starts_with("no task"), "{msg}");
        }
        let back = tool(
            &app,
            "delete_task",
            json!({"id": "00000001", "restore": true}),
        )
        .await;
        assert_eq!(back["title"], before["title"]);
        assert_eq!(back["topic"], before["topic"]);
        assert_eq!(back["labels"], before["labels"]);
        let again = json!({"id": "00000001", "restore": true});
        let msg = tool_error(&app, "delete_task", again).await;
        assert_eq!(msg, "00000001 isn't deleted");
        let msg = tool_error(&app, "delete_task", json!({"id": "WRK-9", "restore": true})).await;
        assert_eq!(msg, "no deleted task \"WRK-9\"");
    }

    #[tokio::test]
    async fn an_agent_deletes_only_in_its_spaces() {
        let mut app = TestApp::with_proxy().await;
        app.router = app.router.layer(axum::Extension(
            "n8n=PER;Claude=*"
                .parse::<crate::mcp::AgentSpaces>()
                .unwrap(),
        ));
        seed(&app).await;
        let r = tool_as(&app, "Claude", "delete_task", json!({"id": "00000001"})).await;
        assert_eq!(r["isError"], false, "{r}");
        for args in [
            json!({"id": "00000002"}),
            json!({"id": "00000001", "restore": true}),
        ] {
            let r = tool_as(&app, "n8n", "delete_task", args).await;
            assert_eq!(r["isError"], true, "{r}");
        }
    }
}
