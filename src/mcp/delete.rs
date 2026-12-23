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
            "id": { "type": "string", "description": "Short id of the task or note, e.g. WRK-12." },
            "restore": { "type": "boolean", "description": "true brings a deleted one back as it was, by the short id it had. Default false." }
        },
        "required": ["id"],
        "additionalProperties": false
    })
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
    let given = given.trim();
    let found: Option<(String, String)> = c
        .query_row(
            "SELECT t.id, t.space_id FROM tasks t JOIN spaces s ON s.id = t.space_id
             WHERE t.deleted = 1 AND s.deleted = 0
               AND (t.id = ?1 OR upper(s.key) || '-' || t.number = upper(?1))",
            [given],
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
        return Err(ToolError("id is required, e.g. WRK-12".into()));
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
        let gone = json!({ "deleted": task["identifier"], "title": task["title"] });
        Ok((id, Some(gone)))
    })
    .await?;
    match gone {
        Some(gone) => Ok(gone),
        None => show(ctx, id).await,
    }
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{seed, tool, tool_as, tool_error};
    use crate::testutil::TestApp;
    use serde_json::json;

    #[tokio::test]
    async fn a_deleted_task_comes_back_as_it_was() {
        let app = TestApp::new().await;
        seed(&app).await;
        let before = tool(&app, "get_task", json!({"id": "WRK-1"})).await;
        let out = tool(&app, "delete_task", json!({"id": "wrk-1"})).await;
        assert_eq!(out, json!({"deleted": "WRK-1", "title": "Fix login bug"}));
        for args in [json!({"id": "WRK-1"}), json!({"id": "nope"})] {
            let msg = tool_error(&app, "delete_task", args).await;
            assert!(msg.starts_with("no task"), "{msg}");
        }
        let back = tool(&app, "delete_task", json!({"id": "wrk-1", "restore": true})).await;
        assert_eq!(back["title"], before["title"]);
        assert_eq!(back["topic"], before["topic"]);
        assert_eq!(back["labels"], before["labels"]);
        let again = json!({"id": "WRK-1", "restore": true});
        let msg = tool_error(&app, "delete_task", again).await;
        assert_eq!(msg, "WRK-1 isn't deleted");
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
        let r = tool_as(&app, "Claude", "delete_task", json!({"id": "WRK-1"})).await;
        assert_eq!(r["isError"], false, "{r}");
        for args in [
            json!({"id": "WRK-2"}),
            json!({"id": "WRK-1", "restore": true}),
        ] {
            let r = tool_as(&app, "n8n", "delete_task", args).await;
            assert_eq!(r["isError"], true, "{r}");
        }
    }
}
