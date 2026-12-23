//! `add_file` and `get_file`: pictures for descriptions, the same ones the
//! web app adds.

use axum::body::Bytes;
use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use futures_util::{StreamExt, stream};
use rusqlite::Connection;
use serde_json::{Value, json};

use super::names::Names;
use super::tools::{Ctx, ToolError, ToolResult};
use super::write::in_write;
use crate::engine::LocalWriter;
use crate::error::ApiError;
use crate::files::{Files, record};
use crate::model::Entity;

/// The largest call `/mcp` takes, in bytes. A picture arrives inside it as
/// text, a third larger than it is.
pub const MAX_CALL: usize = 32 * 1024 * 1024;

pub fn add_file_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "name": { "type": "string", "description": "What the picture shows, or its file name. It becomes the words read out for it." },
            "data": { "type": "string", "description": "The picture in base64: PNG, JPEG, GIF, WebP or AVIF." },
            "task": { "type": "string", "description": "A task or note to show it on, by short id, e.g. 7k3m9x2q. It goes at the end of the description." }
        },
        "required": ["name", "data"],
        "additionalProperties": false
    })
}

pub fn get_file_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "id": { "type": "string", "description": "The id after slate-file: in a description." }
        },
        "required": ["id"],
        "additionalProperties": false
    })
}

fn files<'a>(ctx: &'a Ctx<'_>) -> Result<&'a Files, ToolError> {
    ctx.files
        .as_ref()
        .ok_or_else(|| ToolError("this server keeps no files".into()))
}

fn required<'a>(args: &'a Value, field: &str) -> Result<&'a str, ToolError> {
    args[field]
        .as_str()
        .ok_or_else(|| ToolError(format!("{field} is required")))
}

/// `add_file`: the picture's record, with the Markdown that shows it.
pub async fn add_file(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let files = files(ctx)?;
    let name = required(&args, "name")?;
    let data: String = required(&args, "data")?.split_whitespace().collect();
    let data = BASE64_STANDARD
        .decode(data)
        .map_err(|_| ToolError("data isn't base64".into()))?;

    // A wrong id is found before anything is kept.
    let task = args["task"].as_str().map(str::to_owned);
    if let Some(given) = task.clone() {
        in_write(ctx, move |w, names| find(w.tx(), names, &given).map(drop)).await?;
    }
    let max = ctx.engine.db.call(|c| Ok(record::limit(c)?)).await?;
    let body = stream::iter([Ok::<_, std::convert::Infallible>(Bytes::from(data))]);
    let file = files.receive(body, max).await.map_err(ApiError::from)?;
    let id = uuid::Uuid::now_v7().to_string();
    files
        .keep(ctx.engine, ctx.author(), &id, name, file)
        .await?;
    in_write(ctx, move |w, names| {
        let mut file =
            record::read(w.tx(), &id)?.ok_or_else(|| ToolError("the picture is gone".into()))?;
        if let Some(given) = task {
            let task = find(w.tx(), names, &given)?;
            let old = task["description"].as_str().unwrap_or_default().trim_end();
            let gap = if old.is_empty() { "" } else { "\n\n" };
            let new = format!(
                "{old}{gap}{}",
                file["markdown"].as_str().unwrap_or_default()
            );
            let id = task["id"].as_str().unwrap_or_default();
            w.set(Entity::Task, id, "description", json!(new))?;
            file["task"] = task["short_id"].clone();
        }
        Ok(file)
    })
    .await
}

fn find(c: &Connection, names: &Names, given: &str) -> ToolResult {
    names
        .find_task(c, given)?
        .ok_or_else(|| ToolError(format!("no task {given:?}")))
}

/// Refuses a text that shows a picture the caller can't see: putting it in
/// something of its own would let it look. `was` is the text before.
pub fn check_shown(
    w: &LocalWriter<'_>,
    names: &Names,
    text: Option<&Value>,
    was: &Value,
) -> Result<(), ToolError> {
    let was = was.as_str().unwrap_or_default();
    for id in record::shown_in(text.and_then(Value::as_str).unwrap_or_default()) {
        let had = record::shown_in(was).any(|i| i == id);
        if !had && !may_see(w.tx(), names, w.author().agent.as_deref(), id)? {
            return Err(ToolError(format!("no picture {id:?}")));
        }
    }
    Ok(())
}

/// Whether an agent may see a picture: one limited to some spaces sees
/// those it added, and those that something it may see shows.
fn may_see(c: &Connection, names: &Names, agent: Option<&str>, id: &str) -> rusqlite::Result<bool> {
    let Some(only) = names.only() else {
        return Ok(true);
    };
    let its_own: bool = c.query_row(
        "SELECT EXISTS (SELECT 1 FROM changes WHERE entity = 'file' AND entity_id = ?1
           AND field = 'name' AND agent = ?2)",
        [Some(id), agent],
        |r| r.get(0),
    )?;
    if its_own {
        return Ok(true);
    }
    let shows = format!("(slate-file:{id})");
    let found = |sql: &str| -> rusqlite::Result<Vec<String>> {
        c.prepare(sql)?
            .query_map([&shows], |r| r.get(0))?
            .collect::<Result<_, _>>()
    };
    let spaces = found(
        "SELECT id FROM spaces WHERE deleted = 0 AND instr(notes, ?1) > 0
         UNION
         SELECT space_id FROM habits
         WHERE deleted = 0 AND space_id IS NOT NULL AND instr(notes, ?1) > 0",
    )?;
    if spaces.iter().any(|s| only.contains(s)) {
        return Ok(true);
    }
    let topics = found("SELECT id FROM topics WHERE deleted = 0 AND instr(description, ?1) > 0")?;
    if topics
        .iter()
        .any(|t| names.topics.iter().any(|n| &n.id == t))
    {
        return Ok(true);
    }
    for task in found("SELECT id FROM tasks WHERE deleted = 0 AND instr(description, ?1) > 0")? {
        if names.find_task(c, &task)?.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `get_file`: the picture's record, and under `image` the picture, which
/// [`super::tools::call`] turns into one the model sees.
pub async fn get_file(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let id = required(&args, "id")?.trim();
    let id = id.strip_prefix("slate-file:").unwrap_or(id).to_owned();
    let none = || ToolError(format!("no picture {id:?}"));
    let (only, one, agent) = (ctx.spaces.clone(), id.clone(), ctx.author().agent);
    let mut file = ctx
        .engine
        .db
        .call(move |c| {
            let names = Names::load(c, only.as_deref())?;
            Ok(if may_see(c, &names, agent.as_deref(), &one)? {
                record::read(c, &one)?
            } else {
                None
            })
        })
        .await?
        .ok_or_else(none)?;
    let mut parts = files(ctx)?
        .store
        .open(&id)
        .await
        .map_err(anyhow::Error::from)?
        .ok_or_else(none)?;
    let mut data = Vec::new();
    while let Some(part) = parts.next().await {
        data.extend_from_slice(&part.map_err(anyhow::Error::from)?);
    }
    file["image"] = json!({
        "type": "image",
        "data": BASE64_STANDARD.encode(data),
        "mimeType": file["mime"],
    });
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::AgentSpaces;
    use crate::mcp::test::{call, seed, tool, tool_as, tool_error};
    use crate::testutil::{PNG, TestApp};
    use axum::Extension;

    fn with_files(mut app: TestApp, dir: &std::path::Path) -> TestApp {
        app.router = app.router.layer(Extension(Files::in_folder(dir).unwrap()));
        app
    }

    #[tokio::test]
    async fn an_agent_adds_a_picture_and_looks_at_it() {
        let tmp = tempfile::tempdir().unwrap();
        let app = with_files(TestApp::new().await, tmp.path());
        seed(&app).await;
        let text = json!({"id": "00000003", "description": "Before.\n"});
        tool(&app, "update_task", text).await;
        let data = BASE64_STANDARD.encode(PNG);
        let args = json!({"name": "Garden gate", "data": data, "task": "00000003"});
        let file = tool(&app, "add_file", args).await;
        assert_eq!(
            (&file["task"], &file["width"]),
            (&json!("00000003"), &json!(3))
        );
        let task = tool(&app, "get_task", json!({"id": "00000003"})).await;
        let shows = file["markdown"].as_str().unwrap();
        assert_eq!(task["description"], format!("Before.\n\n{shows}"));

        let id = format!("slate-file:{}", file["id"].as_str().unwrap());
        let args = json!({"name": "get_file", "arguments": {"id": id}});
        let seen = call(&app, "tools/call", args).await;
        let image = json!({"type": "image", "data": data, "mimeType": "image/png"});
        assert_eq!(seen["content"][1], image);
        let said = seen["content"][0]["text"].as_str().unwrap();
        assert!(said.contains("Garden gate") && !said.contains(&data));
    }

    #[tokio::test]
    async fn says_what_is_wrong_and_keeps_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let app = with_files(TestApp::new().await, tmp.path());
        let png = BASE64_STANDARD.encode(PNG);
        for (args, says) in [
            (json!({"name": "a", "data": "%"}), "base64"),
            (json!({"name": "a", "data": "aGk="}), "PNG"),
            (
                json!({"name": "a", "data": png, "task": "00000009"}),
                "00000009",
            ),
            (json!({"name": "a"}), "data"),
        ] {
            let e = tool_error(&app, "add_file", args).await;
            assert!(e.contains(says), "{e}");
        }
        let e = tool_error(&app, "get_file", json!({"id": "nope"})).await;
        assert!(e.contains("nope"), "{e}");
        let kept = std::fs::read_dir(tmp.path()).unwrap().count();
        assert_eq!(kept, 1, "only the folder files arrive in");
        // More than axum's own 2 MB still gets a proper answer.
        let args = json!({"name": "a", "data": "AAAA".repeat(1024 * 1024)});
        let e = tool_error(&app, "add_file", args).await;
        assert!(e.contains("PNG"), "{e}");
    }

    #[tokio::test]
    async fn a_limited_agent_sees_only_its_spaces_pictures() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = with_files(TestApp::with_proxy().await, tmp.path());
        let spaces = "n8n=Personal;Claude=*".parse::<AgentSpaces>().unwrap();
        app.router = app.router.layer(Extension(spaces));
        seed(&app).await;
        let png = BASE64_STANDARD.encode(PNG);
        for (task, sees) in [("00000003", true), ("00000001", false)] {
            let args = json!({"name": "a", "data": png, "task": task});
            let added = tool_as(&app, "Claude", "add_file", args.clone()).await;
            let file: Value =
                serde_json::from_str(added["content"][0]["text"].as_str().unwrap()).unwrap();
            let seen = tool_as(&app, "n8n", "get_file", json!({"id": file["id"]})).await;
            assert_eq!(seen["isError"], !sees, "{task}: {seen}");
            let its = tool_as(&app, "n8n", "add_file", args).await;
            assert_eq!(its["isError"], !sees, "{task}: {its}");
        }

        // Knowing the id of one it can't see isn't enough to show it.
        let file = |r: &Value| -> Value {
            serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap()
        };
        let args = json!({"name": "a", "data": png, "task": "00000001"});
        let hidden = file(&tool_as(&app, "Claude", "add_file", args).await);
        let shows = &hidden["markdown"];
        for (tool, args) in [
            ("create_task", json!({"title": "x", "description": shows})),
            (
                "update_task",
                json!({"id": "00000003", "description": shows}),
            ),
            ("create_topic", json!({"name": "x", "description": shows})),
            ("create_habit", json!({"name": "x", "notes": shows})),
        ] {
            let r = tool_as(&app, "n8n", tool, args).await;
            let refused = r["isError"] == true && r.to_string().contains("no picture");
            assert!(refused, "{tool}: {r}");
        }
        let r = tool_as(&app, "n8n", "get_file", json!({"id": hidden["id"]})).await;
        assert_eq!(r["isError"], true, "{r}");

        // One it added itself, it may see and show, and what's shown stays.
        let args = json!({"name": "a", "data": png});
        let own = file(&tool_as(&app, "n8n", "add_file", args).await);
        let r = tool_as(&app, "n8n", "get_file", json!({"id": own["id"]})).await;
        assert_eq!(r["isError"], false, "{r}");
        for more in ["", " more"] {
            let text = format!("{}{more}", own["markdown"].as_str().unwrap());
            let args = json!({"id": "00000003", "description": text});
            let r = tool_as(&app, "n8n", "update_task", args).await;
            assert_eq!(r["isError"], false, "{r}");
        }
    }
}
