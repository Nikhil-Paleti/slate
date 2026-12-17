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

pub fn update_note_schema() -> Value {
    let props = json!({
        "note": {
            "type": ["integer", "string"],
            "description": "The note's number in the list (1 is the first) or its text."
        },
        "done": { "type": "boolean", "description": "Tick (true) or untick (false)." },
        "text": { "type": "string", "description": "New text." },
        "url": { "type": "string", "description": "New http:// or https:// link, or \"\" for none." },
        "pinned": { "type": "boolean", "description": "Keep it at the top (true) or not (false)." },
        "remove": { "type": "boolean", "description": "Delete the note." }
    });
    schema(props.as_object().cloned().unwrap_or_default(), &["note"])
}

pub fn note_to_task_schema() -> Value {
    let props = json!({
        "note": {
            "type": ["integer", "string"],
            "description": "The note's number in the list (1 is the first) or its text."
        },
        "in_space": {
            "type": "string",
            "description": "Space key for an interest's note, when the interest reaches more than one space."
        }
    });
    schema(props.as_object().cloned().unwrap_or_default(), &["note"])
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

/// Finds one note by number or text: an exact match (ignoring case) first,
/// then the one note whose text contains the words given.
pub fn pick<'a>(list: &'a [Value], given: &Value) -> Result<&'a Value, ToolError> {
    let all = || {
        list.iter()
            .enumerate()
            .map(|(n, i)| format!("{}. {}", n + 1, i["text"].as_str().unwrap_or_default()))
            .collect::<Vec<_>>()
            .join("; ")
    };
    if list.is_empty() {
        return Err(ToolError("there are no notes here yet".into()));
    }
    if let Some(n) = given.as_u64() {
        return usize::try_from(n)
            .ok()
            .and_then(|n| n.checked_sub(1))
            .and_then(|n| list.get(n))
            .ok_or_else(|| ToolError(format!("no note {n}; the notes are: {}", all())));
    }
    let Some(text) = given.as_str().map(|t| t.trim().to_lowercase()) else {
        return Err(ToolError(
            "note is a number (1 is the first) or the note's text".into(),
        ));
    };
    let lower = |i: &Value| i["text"].as_str().unwrap_or_default().to_lowercase();
    if let Some(i) = list.iter().find(|i| lower(i) == text) {
        return Ok(i);
    }
    let found: Vec<&Value> = list.iter().filter(|i| lower(i).contains(&text)).collect();
    match found.as_slice() {
        [one] => Ok(one),
        [] => Err(ToolError(format!(
            "no note like {text:?}; the notes are: {}",
            all()
        ))),
        _ => Err(ToolError(format!(
            "{text:?} fits more than one note; give its number. The notes are: {}",
            all()
        ))),
    }
}

/// The note a call names, found in its target's list as it stands: the
/// target and the note's id.
pub fn find(
    c: &Connection,
    names: &Names,
    args: &Value,
    write: bool,
) -> Result<(Target, String), ToolError> {
    let target = target(c, names, args, write)?;
    let list = notes::list(c, target.parent, &target.id)?;
    let id = pick(&list, &args["note"])?["id"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    Ok((target, id))
}

/// The changes `done`, `text`, `url`, `pinned` and `remove` ask for.
fn changes(args: &Value) -> Result<Vec<(&'static str, Value)>, ToolError> {
    let mut fields: Vec<(&str, Value)> = Vec::new();
    for key in ["done", "pinned"] {
        match &args[key] {
            Value::Null => {}
            Value::Bool(b) => fields.push((key, json!(b))),
            _ => return Err(ToolError(format!("{key} must be true or false"))),
        }
    }
    match &args["text"] {
        Value::Null => {}
        Value::String(t) if !t.trim().is_empty() => fields.push(("text", json!(t.trim()))),
        _ => return Err(ToolError("text must be the note's new text".into())),
    }
    match &args["url"] {
        Value::Null => {}
        Value::String(u) => fields.push(("url", json!(u.trim()))),
        _ => return Err(ToolError("url must be a link, or \"\" for none".into())),
    }
    if args["remove"] == json!(true) {
        fields.push(("deleted", json!(true)));
    }
    if fields.is_empty() {
        return Err(ToolError(
            "nothing to change: give done, text, url, pinned or remove".into(),
        ));
    }
    Ok(fields)
}

/// `update_note` inside an open write: whose note it was.
pub fn update_note_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<Target, ToolError> {
    let fields = changes(args)?;
    let (target, id) = find(w.tx(), names, args, true)?;
    for (field, value) in fields {
        w.set(Entity::Note, &id, field, value)?;
    }
    Ok(target)
}

/// `note_to_task` inside an open write: the new task's id.
pub fn note_to_task_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<String, ToolError> {
    let (target, id) = find(w.tx(), names, args, true)?;
    let mut body = crate::rest::Fields::new();
    match args["in_space"].as_str() {
        Some(key) => {
            body.insert("space_id".into(), json!(names.space(key)?.id));
        }
        None if target.parent == Parent::Interest => {
            let spaces = interests::space_ids(w.tx(), &target.id)?;
            if spaces.len() != 1 {
                let keys: Vec<&str> = names.spaces.iter().map(|s| s.key.as_str()).collect();
                return Err(ToolError(format!(
                    "this interest isn't in exactly one space yet; give in_space, one of {}",
                    keys.join(", ")
                )));
            }
        }
        None => {}
    }
    Ok(crate::rest::notes::to_task_in(w, &id, body)?)
}

/// The notes of whatever a note hangs off, as the note tools answer, for
/// a batch that already ran.
pub fn view_of_note(c: &Connection, names: &Names, note_id: &str) -> Result<Value, ToolError> {
    let (project, interest): (Option<String>, Option<String>) = c.query_row(
        "SELECT project_id, interest_id FROM notes WHERE id = ?1",
        [note_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let args = match (project, interest) {
        (Some(p), _) => json!({ "project": p }),
        (_, Some(i)) => json!({ "interest": i }),
        _ => return Err(ToolError("the note is gone".into())),
    };
    view(c, &target(c, names, &args, false)?)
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

/// `note_to_task`.
pub async fn note_to_task(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let id = in_write(ctx, move |w, names| note_to_task_in(w, names, &args)).await?;
    super::write::show(ctx, id).await
}

/// `update_note`.
pub async fn update_note(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    in_write(ctx, move |w, names| {
        let target = update_note_in(w, names, &args)?;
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
    async fn tick_pin_edit_and_remove() {
        let app = TestApp::new().await;
        seed(&app).await;
        tool(
            &app,
            "add_notes",
            json!({"project": "Launch", "notes": ["Press list", "Press kit", "Venue"]}),
        )
        .await;
        let out = tool(
            &app,
            "update_note",
            json!({"project": "Launch", "note": "venue", "pinned": true}),
        )
        .await;
        assert_eq!(out["notes"][0]["text"], "Venue");
        let out = tool(
            &app,
            "update_note",
            json!({"project": "Launch", "note": 2, "done": true, "url": "https://example.com/p"}),
        )
        .await;
        assert_eq!(
            out["notes"][1],
            json!({"n": 2, "text": "Press list", "url": "https://example.com/p", "done": true, "pinned": false})
        );
        let out = tool(
            &app,
            "update_note",
            json!({"project": "Launch", "note": "kit", "text": "Media kit"}),
        )
        .await;
        assert_eq!(out["notes"][2]["text"], "Media kit");
        let msg = tool_error(
            &app,
            "update_note",
            json!({"project": "Launch", "note": "e", "done": true}),
        )
        .await;
        assert!(
            msg.contains("1. Venue; 2. Press list; 3. Media kit"),
            "{msg}"
        );
        let out = tool(
            &app,
            "update_note",
            json!({"project": "Launch", "note": 1, "remove": true}),
        )
        .await;
        assert_eq!(out["notes"].as_array().unwrap().len(), 2);
        assert_eq!(out["notes"][0]["n"], 1);
        let msg = tool_error(&app, "update_note", json!({"project": "Launch", "note": 1})).await;
        assert!(msg.contains("nothing to change"), "{msg}");
    }

    #[tokio::test]
    async fn batches_take_notes() {
        let app = TestApp::new().await;
        seed(&app).await;
        let steps = json!({"key": "notes-once", "steps": [
            {"tool": "create_project", "args": {"space": "PER", "name": "Garden"}, "as": "g"},
            {"tool": "add_notes", "args": {"project": "@g", "notes": ["Seed list", "Soil"]}},
            {"tool": "update_note", "args": {"project": "@g", "note": "soil", "done": true}}
        ]});
        let out = tool(&app, "batch", steps.clone()).await;
        assert_eq!(out["steps"][2]["item"]["notes"][1]["done"], true);
        let again = tool(&app, "batch", steps).await;
        assert_eq!(again["already_done"], true, "a key runs once");
        assert_eq!(again["items"][0]["name"], "Garden");
        assert_eq!(
            again["items"][1], out["steps"][2]["item"],
            "the notes, once"
        );
        assert_eq!(again["items"].as_array().unwrap().len(), 2);
        let list = tool(&app, "list_notes", json!({"project": "Garden"})).await;
        assert_eq!(list["notes"].as_array().unwrap().len(), 2);
        assert_eq!(list["notes"][1]["done"], true);
    }

    #[tokio::test]
    async fn a_note_becomes_a_task() {
        let app = TestApp::new().await;
        seed(&app).await;
        tool(
            &app,
            "add_notes",
            json!({"project": "Launch", "notes": [{"text": "Book the venue", "url": "https://example.com/v"}, "Logo ideas"]}),
        )
        .await;
        let task = tool(
            &app,
            "note_to_task",
            json!({"project": "Launch", "note": "venue"}),
        )
        .await;
        assert_eq!(task["id"], "WRK-3");
        assert_eq!(task["title"], "Book the venue");
        assert_eq!(task["project"], "Launch");
        let list = tool(&app, "list_notes", json!({"project": "Launch"})).await;
        assert_eq!(list["notes"].as_array().unwrap().len(), 1, "the note went");

        tool(&app, "create_interest", json!({"name": "Blender"})).await;
        tool(
            &app,
            "add_notes",
            json!({"interest": "Blender", "notes": ["Donut tutorial"]}),
        )
        .await;
        let msg = tool_error(
            &app,
            "note_to_task",
            json!({"interest": "Blender", "note": 1}),
        )
        .await;
        assert!(msg.contains("in_space"), "{msg}");
        let task = tool(
            &app,
            "note_to_task",
            json!({"interest": "Blender", "note": 1, "in_space": "PER"}),
        )
        .await;
        assert_eq!(task["id"], "PER-2");
        assert_eq!(task["interest"], "Blender");
    }

    #[tokio::test]
    async fn counts_show_and_notes_are_never_the_next_step() {
        let app = TestApp::new().await;
        seed(&app).await;
        tool(
            &app,
            "create_interest",
            json!({"name": "Blender", "state": "active"}),
        )
        .await;
        tool(
            &app,
            "update_project",
            json!({"project": "Launch", "interest": "Blender"}),
        )
        .await;
        tool(
            &app,
            "add_notes",
            json!({"interest": "Blender", "notes": ["Donut tutorial", "Sculpting course"]}),
        )
        .await;
        tool(
            &app,
            "add_notes",
            json!({"project": "Launch", "notes": ["Press list", "Old idea"]}),
        )
        .await;
        tool(
            &app,
            "update_note",
            json!({"project": "Launch", "note": 2, "done": true}),
        )
        .await;

        let ctx = tool(&app, "get_context", json!({})).await;
        let work = &ctx["spaces"][0];
        assert_eq!(work["projects"][0]["open_notes"], 1);
        assert_eq!(work["interests"][0]["open_notes"], 2);
        assert_eq!(work["interests"][0]["next_step"], "WRK-1 Fix login bug");
        let list = tool(&app, "list_interests", json!({})).await;
        assert_eq!(list["interests"][0]["open_notes"], 2);
        assert_eq!(list["interests"][0]["open_tasks"], 1, "notes aren't tasks");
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
