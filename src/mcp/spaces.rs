//! Tools that make, rename and delete spaces.
//!
//! An agent limited to some spaces can't use them: a new space would be
//! one it can't see, and renaming or deleting is for the owner's agents.

use serde_json::{Value, json};

use super::names::Names;
use super::tools::{Ctx, ToolError, ToolResult};
use super::write::in_write;
use crate::engine::LocalWriter;
use crate::model::Entity;
use crate::rest::{self, Fields};

pub fn create_space_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "name": { "type": "string", "description": "Like Garden." },
            "key": { "type": "string", "description": "1-5 capital letters or digits, starting with a letter, like GAR. Task ids start with it (GAR-1)." }
        },
        "required": ["name", "key"],
        "additionalProperties": false
    })
}

pub fn update_space_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "space": { "type": "string", "description": "Space key or name." },
            "name": { "type": "string", "description": "A new name." },
            "key": { "type": "string", "description": "A new key. Only a space with no tasks can change its key." }
        },
        "required": ["space"],
        "additionalProperties": false
    })
}

pub fn delete_space_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "space": { "type": "string", "description": "Space key or name." }
        },
        "required": ["space"],
        "additionalProperties": false
    })
}

fn refuse_limited(names: &Names) -> Result<(), ToolError> {
    match names.limited {
        true => Err(ToolError(
            "only an agent with every space can make, rename or delete spaces".into(),
        )),
        false => Ok(()),
    }
}

/// The text fields an agent may set on a space, trimmed; keys in capitals.
fn fields(args: &Value) -> Result<Fields, ToolError> {
    let mut f = Fields::new();
    for key in ["name", "key"] {
        match &args[key] {
            Value::Null => {}
            Value::String(s) if s.trim().is_empty() => {
                return Err(ToolError(format!("{key} can't be empty")));
            }
            Value::String(s) if key == "key" => {
                f.insert(key.into(), json!(s.trim().to_ascii_uppercase()));
            }
            Value::String(s) => {
                f.insert(key.into(), json!(s.trim()));
            }
            _ => return Err(ToolError(format!("{key} must be text"))),
        }
    }
    Ok(f)
}

fn view(c: &rusqlite::Connection, id: &str) -> rusqlite::Result<Value> {
    c.query_row("SELECT name, key FROM spaces WHERE id = ?1", [id], |r| {
        Ok(json!({
            "name": r.get::<_, String>(0)?,
            "key": r.get::<_, String>(1)?,
        }))
    })
}

/// `create_space` inside an open write.
fn create_space_in(w: &mut LocalWriter<'_>, names: &Names, args: &Value) -> ToolResult {
    refuse_limited(names)?;
    let mut f = fields(args)?;
    f.insert("id".into(), json!(w.new_id()));
    let defaults = [
        ("position", json!("")),
        ("weekly_min", Value::Null),
        ("day_min", Value::Null),
        ("deleted", json!(false)),
    ];
    let (id, fields) = rest::prepare(f, &defaults, &["name", "key"])?;
    rest::insert_in(w, Entity::Space, &id, fields)?;
    Ok(view(w.tx(), &id)?)
}

/// `update_space` inside an open write.
fn update_space_in(w: &mut LocalWriter<'_>, names: &Names, args: &Value) -> ToolResult {
    refuse_limited(names)?;
    let id = names
        .space(args["space"].as_str().unwrap_or_default())?
        .id
        .clone();
    let f = fields(args)?;
    if f.is_empty() {
        return Err(ToolError("nothing to change".into()));
    }
    rest::update_in(w, Entity::Space, &id, f)?;
    Ok(view(w.tx(), &id)?)
}

/// `delete_space` inside an open write.
fn delete_space_in(w: &mut LocalWriter<'_>, names: &Names, args: &Value) -> ToolResult {
    refuse_limited(names)?;
    let space = names.space(args["space"].as_str().unwrap_or_default())?;
    let tasks = rest::spaces::delete_in(w, &space.id)?;
    Ok(json!({ "deleted": space.key, "tasks": tasks }))
}

/// `create_space`.
pub async fn create_space(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    in_write(ctx, move |w, names| create_space_in(w, names, &args)).await
}

/// `update_space`.
pub async fn update_space(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    in_write(ctx, move |w, names| update_space_in(w, names, &args)).await
}

/// `delete_space`.
pub async fn delete_space(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    in_write(ctx, move |w, names| delete_space_in(w, names, &args)).await
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{seed, tool, tool_as, tool_error};
    use crate::testutil::TestApp;
    use serde_json::json;

    #[tokio::test]
    async fn make_rename_and_delete_a_space() {
        let app = TestApp::new().await;
        seed(&app).await;
        let s = tool(
            &app,
            "create_space",
            json!({"name": "Garden", "key": "gar"}),
        )
        .await;
        assert_eq!(s, json!({"name": "Garden", "key": "GAR"}));
        let msg = tool_error(&app, "create_space", json!({"name": "Other", "key": "GAR"})).await;
        assert!(msg.contains("already uses the key"), "{msg}");
        let msg = tool_error(&app, "create_space", json!({"name": "Bad", "key": "1X"})).await;
        assert!(msg.contains("capital letters"), "{msg}");

        let s = tool(
            &app,
            "update_space",
            json!({"space": "GAR", "name": "Yard", "key": "YRD"}),
        )
        .await;
        assert_eq!(s, json!({"name": "Yard", "key": "YRD"}));
        tool(
            &app,
            "create_task",
            json!({"space": "YRD", "title": "Mulch"}),
        )
        .await;
        let msg = tool_error(&app, "update_space", json!({"space": "YRD", "key": "GAR"})).await;
        assert!(msg.contains("can't change"), "{msg}");

        let out = tool(&app, "delete_space", json!({"space": "Yard"})).await;
        assert_eq!(out, json!({"deleted": "YRD", "tasks": 1}));
        let spaces = tool(&app, "list_spaces", json!({})).await;
        assert!(!spaces.to_string().contains("YRD"), "{spaces}");
        let found = tool(
            &app,
            "list_tasks",
            json!({"query": "Mulch", "status": "all"}),
        )
        .await;
        assert!(!found.to_string().contains("Mulch"), "{found}");
    }

    #[tokio::test]
    async fn limited_agents_cant_change_spaces() {
        let mut app = TestApp::with_proxy().await;
        app.router = app.router.layer(axum::Extension(
            "n8n=PER;Claude=*"
                .parse::<crate::mcp::AgentSpaces>()
                .unwrap(),
        ));
        seed(&app).await;
        for (name, args) in [
            ("create_space", json!({"name": "Garden", "key": "GAR"})),
            ("update_space", json!({"space": "PER", "name": "Home"})),
            ("delete_space", json!({"space": "PER"})),
        ] {
            let out = tool_as(&app, "n8n", name, args).await;
            assert_eq!(out["isError"], true, "{name}: {out}");
            assert!(out.to_string().contains("every space"), "{name}: {out}");
        }
    }
}
