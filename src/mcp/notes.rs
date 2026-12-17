//! Tools for notes on projects and interests: things worth keeping about
//! them that aren't work to do, like a link or an idea. Notes never show
//! up as tasks. Agents name a note by its number in the list (1 is the
//! first) or its text, so they never need ids.
//!
//! A project's notes follow its space. An interest has no space, so an
//! agent limited to some spaces sees the notes of the interests that reach
//! them and can't change any.

use rusqlite::Connection;
use serde_json::{Value, json};

use super::names::Names;
use super::tools::{Ctx, ToolError, ToolResult};
use super::write::in_write;
use crate::engine::LocalWriter;
use crate::interests;
use crate::model::Entity;
use crate::notes::{self, Parent};

/// Most notes one call adds.
const MAX_ADD: usize = 100;

/// The `project`, `space` and `interest` arguments every note tool takes.
fn target_props() -> serde_json::Map<String, Value> {
    let props = json!({
        "project": { "type": "string", "description": "Project name or id whose notes these are." },
        "space": { "type": "string", "description": "Space key, to tell apart two projects with one name." },
        "interest": { "type": "string", "description": "Interest name or id whose notes these are. Give project or interest, not both." }
    });
    props.as_object().cloned().unwrap_or_default()
}

fn schema(mut props: serde_json::Map<String, Value>, required: &[&str]) -> Value {
    let mut all = target_props();
    all.append(&mut props);
    json!({
        "type": "object",
        "properties": all,
        "required": required,
        "additionalProperties": false
    })
}

pub fn list_notes_schema() -> Value {
    schema(serde_json::Map::new(), &[])
}

pub fn add_notes_schema() -> Value {
    let props = json!({
        "notes": {
            "type": "array",
            "minItems": 1,
            "items": {
                "anyOf": [
                    { "type": "string" },
                    {
                        "type": "object",
                        "properties": {
                            "text": { "type": "string" },
                            "url": { "type": "string", "description": "An http:// or https:// link." },
                            "pinned": { "type": "boolean", "description": "Keep it at the top." }
                        },
                        "required": ["text"],
                        "additionalProperties": false
                    }
                ]
            },
            "description": "Notes to add at the end, in this order: text, or {text, url, pinned}."
        }
    });
    schema(props.as_object().cloned().unwrap_or_default(), &["notes"])
}

/// Whose notes a call is about.
pub struct Target {
    pub parent: Parent,
    pub id: String,
    /// How the answer names it: `{"project": "Launch", "space": "WRK"}`.
    pub label: Value,
}

/// Finds the project or interest a call names. `write` refuses an
/// interest to an agent limited to some spaces.
pub fn target(
    c: &Connection,
    names: &Names,
    args: &Value,
    write: bool,
) -> Result<Target, ToolError> {
    let project = args["project"].as_str().map(str::trim);
    let interest = args["interest"].as_str().map(str::trim);
    match (project, interest) {
        (Some(p), None) => {
            let space = match args["space"].as_str() {
                Some(s) => Some(names.space(s)?.id.clone()),
                None => None,
            };
            let p = names.project(p, space.as_deref())?;
            let key = p.space_id.as_deref().and_then(|s| names.space_key(s));
            Ok(Target {
                parent: Parent::Project,
                id: p.id.clone(),
                label: json!({ "project": p.name, "space": key }),
            })
        }
        (None, Some(i)) => {
            if write {
                super::interests::refuse_limited_names(names)?;
            }
            let found = match interests::resolve(c, i)? {
                Some(id) => interests::read(c, &id)?,
                None => None,
            };
            let visible = |i: &Value| {
                !names.limited
                    || i["spaces"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .any(|k| names.spaces.iter().any(|s| s.key == k))
            };
            match found.filter(visible) {
                Some(found) => Ok(Target {
                    parent: Parent::Interest,
                    id: found["id"].as_str().unwrap_or_default().to_owned(),
                    label: json!({ "interest": found["name"] }),
                }),
                None => Err(ToolError(format!("no interest {i:?}; see list_interests"))),
            }
        }
        (Some(_), Some(_)) => Err(ToolError("give project or interest, not both".into())),
        (None, None) => Err(ToolError(
            "give the project or interest whose notes these are".into(),
        )),
    }
}

/// Notes in the agent's shape: numbered from 1, a link only when there is one.
pub fn shape(list: &[Value]) -> Value {
    list.iter()
        .enumerate()
        .map(|(n, note)| {
            let mut out = json!({
                "n": n + 1,
                "text": note["text"],
                "done": note["done"],
                "pinned": note["pinned"],
            });
            if note["url"].as_str().is_some_and(|u| !u.is_empty()) {
                out["url"] = note["url"].clone();
            }
            out
        })
        .collect()
}

/// The answer of every note tool: whose notes, and all of them.
pub fn view(c: &Connection, target: &Target) -> ToolResult {
    let list = notes::list(c, target.parent, &target.id)?;
    let mut out = target.label.clone();
    out["notes"] = shape(&list);
    Ok(out)
}

/// One note to add: (text, url, pinned).
type NewNote = (String, String, bool);

/// The notes an `add_notes` call gives, trimmed: none empty, at most
/// [`MAX_ADD`].
fn new_notes(v: &Value) -> Result<Vec<NewNote>, ToolError> {
    let bad = || ToolError("notes is a list of texts or {text, url, pinned}, none empty".into());
    let list = v.as_array().filter(|l| !l.is_empty()).ok_or_else(bad)?;
    if list.len() > MAX_ADD {
        return Err(ToolError(format!("at most {MAX_ADD} notes at a time")));
    }
    list.iter()
        .map(|n| {
            let (text, url, pinned) = match n {
                Value::String(t) => (t.as_str(), "", false),
                Value::Object(_) => (
                    n["text"].as_str().ok_or_else(bad)?,
                    n["url"].as_str().unwrap_or_default(),
                    n["pinned"].as_bool().unwrap_or(false),
                ),
                _ => return Err(bad()),
            };
            let text = text.trim();
            if text.is_empty() {
                return Err(bad());
            }
            Ok((text.to_owned(), url.trim().to_owned(), pinned))
        })
        .collect()
}

/// Adds notes to the end of a project's or interest's list inside an open
/// write.
pub fn add_in(w: &mut LocalWriter<'_>, target: &Target, new: Vec<NewNote>) -> anyhow::Result<()> {
    for (text, url, pinned) in new {
        let id = w.new_id();
        let position = notes::next_position(w.tx(), target.parent, &target.id)?;
        w.set(Entity::Note, &id, target.parent.column(), json!(target.id))?;
        w.set(Entity::Note, &id, "text", json!(text))?;
        w.set(Entity::Note, &id, "url", json!(url))?;
        w.set(Entity::Note, &id, "done", json!(false))?;
        w.set(Entity::Note, &id, "pinned", json!(pinned))?;
        w.set(Entity::Note, &id, "position", json!(position))?;
        w.set(Entity::Note, &id, "deleted", json!(false))?;
    }
    Ok(())
}

/// `add_notes` inside an open write: whose notes they are.
pub fn add_notes_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<Target, ToolError> {
    let new = new_notes(&args["notes"])?;
    let target = target(w.tx(), names, args, true)?;
    add_in(w, &target, new)?;
    Ok(target)
}

/// `list_notes`.
pub async fn list_notes(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let only = ctx.spaces.clone();
    ctx.engine
        .db
        .call(move |c| {
            let names = Names::load(c, only.as_deref())?;
            Ok(target(c, &names, &args, false).and_then(|t| view(c, &t)))
        })
        .await?
}

/// `add_notes`.
pub async fn add_notes(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    in_write(ctx, move |w, names| {
        let target = add_notes_in(w, names, &args)?;
        view(w.tx(), &target)
    })
    .await
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{ME, seed, tool, tool_as, tool_error};
    use crate::testutil::TestApp;
    use axum::http::{Method, StatusCode};
    use serde_json::{Value, json};

    #[tokio::test]
    async fn add_and_list_on_a_project_and_an_interest() {
        let app = TestApp::new().await;
        seed(&app).await;
        let out = tool(
            &app,
            "add_notes",
            json!({"project": "launch", "notes": [
                " Press list ",
                {"text": "Brand kit", "url": "https://example.com/kit", "pinned": true}
            ]}),
        )
        .await;
        assert_eq!(out["project"], "Launch");
        assert_eq!(out["space"], "WRK");
        assert_eq!(
            out["notes"],
            json!([
                {"n": 1, "text": "Brand kit", "url": "https://example.com/kit", "done": false, "pinned": true},
                {"n": 2, "text": "Press list", "done": false, "pinned": false}
            ])
        );

        tool(&app, "create_interest", json!({"name": "Blender"})).await;
        let out = tool(
            &app,
            "add_notes",
            json!({"interest": "blender", "notes": ["Donut tutorial"]}),
        )
        .await;
        assert_eq!(out["interest"], "Blender");
        assert_eq!(out["notes"][0]["text"], "Donut tutorial");
        let list = tool(&app, "list_notes", json!({"interest": "Blender"})).await;
        assert_eq!(list, out);

        // Notes never show up as tasks.
        let tasks = tool(&app, "list_tasks", json!({})).await;
        assert!(!tasks.to_string().contains("Donut"), "{tasks}");
        assert!(!tasks.to_string().contains("Press list"), "{tasks}");
    }

    #[tokio::test]
    async fn explains_what_it_cant_do() {
        let app = TestApp::new().await;
        seed(&app).await;
        let msg = tool_error(&app, "list_notes", json!({})).await;
        assert!(msg.contains("project or interest"), "{msg}");
        let msg = tool_error(
            &app,
            "list_notes",
            json!({"project": "Launch", "interest": "x"}),
        )
        .await;
        assert!(msg.contains("not both"), "{msg}");
        let msg = tool_error(&app, "list_notes", json!({"interest": "Chess"})).await;
        assert!(msg.contains("no interest"), "{msg}");
        let msg = tool_error(
            &app,
            "add_notes",
            json!({"project": "Launch", "notes": ["", "x"]}),
        )
        .await;
        assert!(msg.contains("none empty"), "{msg}");
        let msg = tool_error(
            &app,
            "add_notes",
            json!({"project": "Launch", "notes": [{"text": "x", "url": "javascript:alert(1)"}]}),
        )
        .await;
        assert!(msg.contains("http"), "{msg}");
        let list = tool(&app, "list_notes", json!({"project": "Launch"})).await;
        assert_eq!(list["notes"], json!([]), "nothing saved");
    }

    #[tokio::test]
    async fn limited_agents_keep_to_their_spaces() {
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
        let r = tool_as(&app, "Claude", "create_interest", json!({"name": "Rust"})).await;
        let rust = text(&r)["id"].as_str().unwrap().to_owned();
        let (status, _) = app
            .request_with(
                Method::PATCH,
                "/api/projects/launch",
                Some(json!({"interest_id": rust})),
                &ME,
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        let r = tool_as(
            &app,
            "Claude",
            "add_notes",
            json!({"interest": "Rust", "notes": ["The book"]}),
        )
        .await;
        assert_eq!(r["isError"], false, "{r}");

        let r = tool_as(&app, "n8n", "list_notes", json!({"project": "Launch"})).await;
        assert_eq!(r["isError"], true, "Launch is at work");
        let r = tool_as(&app, "n8n", "list_notes", json!({"interest": "Rust"})).await;
        assert_eq!(r["isError"], true, "Rust is only at work");
        let r = tool_as(
            &app,
            "n8n",
            "add_notes",
            json!({"interest": "Rust", "notes": ["x"]}),
        )
        .await;
        assert_eq!(r["isError"], true);
        assert!(text(&r).to_string().contains("every space"), "{r}");
    }
}
