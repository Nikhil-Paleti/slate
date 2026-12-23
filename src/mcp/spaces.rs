//! Tools for spaces: the things Nikhil keeps coming back to, each with
//! its topics, tasks and habits.
//!
//! An agent limited to some of them sees only those, and can't make or
//! change any: a new one would be out of its sight, and a limit goes by
//! name.

use serde_json::{Value, json};

use super::delete::{deleted_named, restoring};
use super::names::Names;
use super::tools::{Ctx, ToolError, ToolResult};
use super::write::in_write;
use crate::engine::LocalWriter;
use crate::model::{Entity, HABIT_COLORS};
use crate::resolve::squash;
use crate::rest::{self, Fields};
use crate::{space_moves, spaces};

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// A space's states as agents know them. In the data, closed is `archived`.
const SPACE_STATES: &[&str] = &["active", "someday", "closed"];

fn stored_state(state: &str) -> &str {
    if state == "closed" { "archived" } else { state }
}

pub fn list_spaces_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "state": { "type": "string", "enum": SPACE_STATES, "description": "Only this state. Default: all but closed." }
        },
        "additionalProperties": false
    })
}

fn fields_schema(required: &[&str], with_space: bool) -> Value {
    let mut props = json!({
        "name": { "type": "string" },
        "why": { "type": "string", "description": "One line on why it matters to the owner." },
        "notes": { "type": "string", "description": "Markdown." },
        "state": { "type": "string", "enum": SPACE_STATES, "description": "active (any number), someday (parked) or closed (finished with: it leaves lists with what's in no other open space, all of it as it was when the space is active again)." },
        "color": { "type": "string", "enum": HABIT_COLORS },
        "icon": { "type": "string", "description": "A mica icon name, like cpu or camera." }
    });
    if with_space {
        props["space"] = json!({ "type": "string", "description": "The space's name or id." });
        props["name"] = json!({ "type": "string", "description": "A new name." });
    }
    json!({
        "type": "object",
        "properties": props,
        "required": required,
        "additionalProperties": false
    })
}

pub fn create_space_schema() -> Value {
    fields_schema(&["name"], false)
}

pub fn update_space_schema() -> Value {
    fields_schema(&["space"], true)
}

/// A space as an agent sees it: short, in minutes and days.
fn short(i: &Value, now: i64) -> Value {
    let next = &i["next_task"];
    let mut out = json!({
        "id": i["id"],
        "name": i["name"],
        "why": i["why"],
        "state": if i["state"] == "archived" { json!("closed") } else { i["state"].clone() },
        "next_step": match (next["short_id"].as_str(), next["title"].as_str()) {
            (Some(id), Some(t)) => json!(format!("{id} {t}")),
            (None, Some(t)) => json!(t),
            _ => Value::Null,
        },
        "open_tasks": i["counts"]["open_tasks"],
        "open_notes": i["counts"]["open_notes"],
        "topics": i["counts"]["topics"],
        "habits": i["counts"]["habits"],
        "minutes_this_week": i["time"]["week_ms"].as_i64().unwrap_or(0) / 60_000,
        "minutes_total": i["time"]["total_ms"].as_i64().unwrap_or(0) / 60_000,
        "days_since_active": i["last_active_at"].as_i64().map(|t| (now - t).max(0) / DAY_MS),
    });
    for field in ["notes", "color", "icon"] {
        if i[field].as_str().is_some_and(|v| !v.is_empty()) {
            out[field] = i[field].clone();
        }
    }
    out
}

fn now_ms() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

/// The schema of the `space` argument other tools take.
pub fn link_schema(what: &str) -> Value {
    json!({ "type": ["string", "null"], "description": format!(
        "Space name or id (see list_spaces) this {what} belongs to, or null for none."
    ) })
}

/// The schema of the `spaces` argument: every space a topic or a task is in.
pub fn spaces_schema(what: &str) -> Value {
    json!({ "type": ["array", "null"], "items": { "type": "string" }, "description": format!(
        "Space names or ids (see list_spaces), the main one first: {what}"
    ) })
}

/// The ids of the spaces an argument names, in its order.
pub fn space_ids(names: &Names, arg: &Value, field: &str) -> Result<Vec<String>, ToolError> {
    let bad = || ToolError(format!("{field} is a list of space names"));
    let given = match arg {
        Value::Null => return Ok(Vec::new()),
        Value::Array(a) => a,
        _ => return Err(bad()),
    };
    let mut ids = Vec::new();
    for name in given {
        let name = name.as_str().ok_or_else(bad)?;
        let id = names.space(name)?.id.clone();
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    Ok(ids)
}

/// Keeps the spaces a limited caller can't see in the `spaces` to write,
/// which it couldn't name, each where it was in `now`.
pub fn keep_unseen(names: &Names, now: &[String], f: &mut Fields) {
    let Some(Value::Array(spaces)) = f.get_mut("spaces") else {
        return;
    };
    for (n, id) in now.iter().enumerate() {
        if names.limited && names.space_name(id).is_none() {
            spaces.insert(n.min(spaces.len()), json!(id));
        }
    }
}

/// Works `add_spaces` and `remove_spaces` into the `spaces` to write, starting
/// from the ones given or else the ones it's in now.
pub fn add_and_remove(
    names: &Names,
    args: &Value,
    now: &Value,
    f: &mut Fields,
) -> Result<(), ToolError> {
    let add = space_ids(names, &args["add_spaces"], "add_spaces")?;
    let remove = space_ids(names, &args["remove_spaces"], "remove_spaces")?;
    if add.is_empty() && remove.is_empty() {
        return Ok(());
    }
    let from = f.get("spaces").unwrap_or(now);
    let mut ids: Vec<String> = serde_json::from_value(from.clone()).unwrap_or_default();
    ids.extend(add);
    ids.retain(|i| !remove.contains(i));
    f.insert("spaces".into(), json!(ids));
    Ok(())
}

/// Turns a `space` argument into a `space_id` value: an id, or null.
pub fn link(names: &Names, arg: &Value) -> Result<Value, ToolError> {
    match arg {
        Value::Null => Ok(Value::Null),
        Value::String(name) => Ok(json!(names.space(name)?.id)),
        _ => Err(ToolError("space must be a name or null".into())),
    }
}

/// `list_spaces`.
pub async fn list_spaces(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let state = args["state"].as_str().map(|s| stored_state(s).to_owned());
    let only = ctx.spaces.clone();
    let rows = ctx
        .engine
        .db
        .call(move |c| {
            let names = Names::load(c, only.as_deref())?;
            let mut rows = spaces::list(c, state.as_deref())?;
            rows.retain(|i| {
                i["id"]
                    .as_str()
                    .is_some_and(|id| names.space_name(id).is_some())
            });
            Ok(rows)
        })
        .await?;
    let all_states = args["state"].is_null();
    let now = now_ms();
    let out: Vec<Value> = rows
        .iter()
        .filter(|i| !(all_states && i["state"] == "archived"))
        .map(|i| short(i, now))
        .collect();
    let active = rows.iter().filter(|i| i["state"] == "active").count();
    Ok(json!({ "spaces": out, "active": active }))
}

/// The fields an agent may set, trimmed.
fn fields(args: &Value) -> Result<Fields, ToolError> {
    let mut f = Fields::new();
    for key in ["name", "why", "notes", "state", "color", "icon"] {
        match &args[key] {
            Value::Null => {}
            Value::String(s) => {
                f.insert(key.into(), json!(s.trim()));
            }
            _ => return Err(ToolError(format!("{key} must be text"))),
        }
    }
    if let Some(Value::String(s)) = f.get_mut("state") {
        *s = stored_state(s).to_owned();
    }
    if f.get("name").is_some_and(|n| n == "") {
        return Err(ToolError("name can't be empty".into()));
    }
    Ok(f)
}

async fn show(ctx: &Ctx<'_>, id: String) -> ToolResult {
    ctx.engine.db.call(move |c| Ok(space_view(c, &id))).await?
}

/// One space as the space tools answer.
pub fn space_view(c: &rusqlite::Connection, id: &str) -> ToolResult {
    let i = spaces::read(c, id)?.ok_or_else(|| ToolError("no such space".into()))?;
    Ok(short(&i, now_ms()))
}

pub(super) fn refuse_limited_names(names: &Names) -> Result<(), ToolError> {
    match names.limited {
        true => Err(ToolError(
            "only an agent that may use every space can make or change them".into(),
        )),
        false => Ok(()),
    }
}

/// `create_space` inside an open write: the new space's id. New ones
/// start as someday.
pub fn create_space_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<String, ToolError> {
    refuse_limited_names(names)?;
    let mut f = fields(args)?;
    let Some(name) = f.get("name").and_then(Value::as_str) else {
        return Err(ToolError("name is required".into()));
    };
    if spaces::named(w.tx(), name)?.is_some() {
        return Err(ToolError(format!("a space {name:?} already exists")));
    }
    let defaults = [
        ("why", json!("")),
        ("notes", json!("")),
        ("state", json!("someday")),
        ("color", json!("")),
        ("icon", json!("")),
        ("position", json!("")),
        ("deleted", json!(false)),
    ];
    f.insert("id".into(), json!(w.new_id()));
    let (id, fields) = rest::prepare(f, &defaults, &["name"])?;
    rest::insert_in(w, Entity::Space, &id, fields)?;
    Ok(id)
}

/// `update_space` inside an open write: the space's id.
pub fn update_space_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<String, ToolError> {
    refuse_limited_names(names)?;
    let which = args["space"].as_str().unwrap_or_default();
    let id = names.space(which)?.id.clone();
    let f = fields(args)?;
    if f.is_empty() {
        return Err(ToolError("nothing to change".into()));
    }
    rest::update_in(w, Entity::Space, &id, f)?;
    Ok(id)
}

/// `create_space`.
pub async fn create_space(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let id = in_write(ctx, move |w, names| create_space_in(w, names, &args)).await?;
    show(ctx, id).await
}

/// `update_space`.
pub async fn update_space(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let id = in_write(ctx, move |w, names| update_space_in(w, names, &args)).await?;
    show(ctx, id).await
}

pub fn remove_space_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "space": { "type": "string", "description": "The space's whole name, or its id." },
            "move_to": { "type": "string", "description": "The space (name or id) that takes the topics, tasks, notes and habits that are in no other." },
            "delete_contents": { "type": "boolean", "description": "true deletes the topics, tasks and notes that are in no other space with it; its habits stay, in no space." },
            "restore": { "type": "boolean", "description": "true brings a deleted one back, by its whole name or id, with its topics, tasks, notes, habits and canvas as they were. What was moved again since stays where it is, and is named in left. Default false." }
        },
        "required": ["space"],
        "additionalProperties": false
    })
}

pub fn make_space_from_topic_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "topic": { "type": "string", "description": "The topic's name or id." }
        },
        "required": ["topic"],
        "additionalProperties": false
    })
}

/// "2 topics (Shed, Attic)", a few of the names, or nothing for none.
fn some_of(names: &[String], one: &str) -> Option<String> {
    let mut some: Vec<&str> = names.iter().take(3).map(String::as_str).collect();
    if names.len() > 3 {
        some.push("…");
    }
    let s = if names.len() == 1 { "" } else { "s" };
    (!names.is_empty()).then(|| format!("{} {one}{s} ({})", names.len(), some.join(", ")))
}

/// Brings the deleted space back: the space, how much came with it, and
/// what stayed elsewhere.
fn restore_space_in(w: &mut LocalWriter<'_>, names: &Names, given: &str) -> ToolResult {
    let id = deleted_named(w.tx(), names, Entity::Space, given)?
        .ok_or_else(|| ToolError(format!("no deleted space {given:?}")))?;
    let name: String = w
        .tx()
        .query_row("SELECT name FROM spaces WHERE id = ?1", [&id], |r| r.get(0))?;
    if spaces::named(w.tx(), &name)?.is_some() {
        return Err(ToolError(format!(
            "another space is named {name:?} now; rename that one first with update_space"
        )));
    }
    let done = space_moves::restore_in(w, &id)?;
    let mut out = space_view(w.tx(), &id)?;
    out["restored"] = json!({ "topics": done.topics, "tasks": done.tasks, "habits": done.habits });
    if !done.left.is_empty() {
        out["left"] = json!(done.left);
    }
    Ok(out)
}

/// `remove_space`.
pub async fn remove_space(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let restore = restoring(&args)?;
    in_write(ctx, move |w, names| {
        refuse_limited_names(names)?;
        let given = args["space"].as_str().unwrap_or_default();
        if restore {
            return restore_space_in(w, names, given.trim());
        }
        // The start of a name is enough to change a space, not to delete it.
        let whole =
            |a: &&super::names::Space| a.id == given.trim() || squash(&a.name) == squash(given);
        let space = Some(names.space(given)?).filter(whole).ok_or_else(|| {
            ToolError(format!(
                "give the whole name of the space to delete, not {given:?}"
            ))
        })?;
        let delete = match &args["delete_contents"] {
            Value::Null | Value::Bool(false) => false,
            Value::Bool(true) => true,
            _ => return Err(ToolError("delete_contents must be true or false".into())),
        };
        let to = match args["move_to"].as_str() {
            Some(_) if delete => {
                return Err(ToolError(
                    "send move_to or delete_contents, not both".into(),
                ));
            }
            Some(to) => Some(names.space(to)?),
            None => None,
        };
        let held = space_moves::held_by(w.tx(), &space.id)?;
        let only: Vec<String> = [some_of(&held.topics, "topic"), some_of(&held.tasks, "task")]
            .into_iter()
            .flatten()
            .collect();
        if !only.is_empty() && to.is_none() && !delete {
            return Err(ToolError(format!(
                "{} holds {} in no other space, so nothing was deleted. Ask the owner where that \
                 goes: send move_to with a space, or delete_contents: true to delete it too",
                space.name,
                only.join(" and ")
            )));
        }
        let done = space_moves::remove_in(w, &space.id, to.map(|a| a.id.as_str()))?;
        let mut out = json!({ "deleted": space.name, "id": space.id });
        match to {
            Some(to) => {
                out["moved_to"] = json!(to.name);
                out["moved"] = json!({ "topics": done.moved_topics, "tasks": done.moved_tasks });
            }
            None => {
                out["deleted_with_it"] =
                    json!({ "topics": done.deleted_topics, "tasks": done.deleted_tasks });
            }
        }
        Ok(out)
    })
    .await
}

/// `make_space_from_topic`: the new space.
pub async fn make_space_from_topic(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let id = in_write(ctx, move |w, names| {
        refuse_limited_names(names)?;
        let topic = names.topic(args["topic"].as_str().unwrap_or_default())?;
        if spaces::named(w.tx(), &topic.name)?.is_some() {
            return Err(ToolError(format!(
                "a space {:?} already exists; rename the topic first, or put it in that space",
                topic.name
            )));
        }
        Ok(space_moves::from_topic_in(w, &topic.id)?)
    })
    .await?;
    show(ctx, id).await
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{ME, items, seed, tool, tool_as, tool_error};
    use crate::testutil::TestApp;
    use axum::http::{Method, StatusCode};
    use serde_json::{Value, json};

    #[tokio::test]
    async fn spaces_over_mcp() {
        let app = TestApp::new().await;
        seed(&app).await;
        let rl = tool(
            &app,
            "create_space",
            json!({"name": "RL", "why": "Better policies at work"}),
        )
        .await;
        assert_eq!(rl["state"], "someday");
        assert_eq!(rl["next_step"], Value::Null);
        let msg = tool_error(&app, "create_space", json!({"name": "rl"})).await;
        assert!(msg.contains("already"), "{msg}");

        // Link the Launch topic; its open task becomes the next step.
        let (status, _) = app
            .request_with(
                Method::PATCH,
                "/api/v2/topics/launch",
                Some(json!({"space_id": rl["id"]})),
                &ME,
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        let rl = tool(
            &app,
            "update_space",
            json!({"space": "RL", "state": "active"}),
        )
        .await;
        assert_eq!(rl["state"], "active");
        assert!(rl.get("notes").is_none(), "nothing to say: {rl}");
        let look =
            json!({"space": "RL", "notes": "Start with PPO", "color": "teal", "icon": "cpu"});
        tool(&app, "update_space", look).await;
        let all = tool(&app, "list_spaces", json!({"state": "active"})).await;
        let shown = items(&all, "spaces").pop().unwrap();
        assert_eq!(
            (&shown["notes"], &shown["color"], &shown["icon"]),
            (&json!("Start with PPO"), &json!("teal"), &json!("cpu"))
        );
        assert_eq!(rl["next_step"], "00000001 Fix login bug");
        assert_eq!(rl["open_tasks"], 1);

        for name in ["Rust", "Kernels", "Bazel"] {
            tool(
                &app,
                "create_space",
                json!({"name": name, "state": "active"}),
            )
            .await;
        }
        // A fifth active one is fine: nothing caps them.
        let pb = tool(
            &app,
            "create_space",
            json!({"name": "Pickleball", "state": "active"}),
        )
        .await;
        assert_eq!(pb["state"], "active");
        tool(
            &app,
            "update_space",
            json!({"space": "Bazel", "state": "closed"}),
        )
        .await;

        let all = tool(&app, "list_spaces", json!({})).await;
        assert_eq!(all["active"], 6, "with the two from the start");
        let names: Vec<&str> = all["spaces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            ["Work", "Personal", "RL", "Rust", "Kernels", "Pickleball"],
            "closed left out"
        );
        // The old name for closed still works.
        for state in ["closed", "archived"] {
            let closed = tool(&app, "list_spaces", json!({ "state": state })).await;
            assert_eq!(closed["spaces"][0]["name"], "Bazel");
            assert_eq!(closed["spaces"][0]["state"], "closed");
        }
    }

    #[tokio::test]
    async fn spaces_by_whole_name_or_a_unique_start() {
        let app = TestApp::new().await;
        seed(&app).await;
        tool(&app, "create_space", json!({"name": "Rust"})).await;
        tool(&app, "create_space", json!({"name": "Rust embedded"})).await;
        tool(&app, "create_space", json!({"name": "Cooking"})).await;
        let link = |name: &'static str| {
            let app = &app;
            async move {
                tool(
                    app,
                    "create_task",
                    json!({"title": format!("For {name}"), "spaces": [name]}),
                )
                .await["spaces"][0]
                    .clone()
            }
        };
        assert_eq!(link("rust").await, "Rust", "the whole name wins");
        assert_eq!(link("rust-emb").await, "Rust embedded");
        assert_eq!(link("cook").await, "Cooking");
        let err = tool_error(
            &app,
            "create_task",
            json!({"title": "Which one", "spaces": ["ru"]}),
        )
        .await;
        assert!(err.contains("\"Rust\" or \"Rust embedded\""), "{err}");
        // Two of one name are never picked between.
        app.post("/api/v2/spaces", json!({"id": "dup", "name": "cooking"}))
            .await;
        let err = tool_error(
            &app,
            "update_space",
            json!({"space": "Cooking", "why": "dinner"}),
        )
        .await;
        assert!(err.contains("could be the space"), "{err}");
        let err = tool_error(&app, "create_space", json!({"name": "rust"})).await;
        assert!(err.contains("already exists"), "{err}");
    }

    #[tokio::test]
    async fn tasks_topics_and_habits_link_to_spaces() {
        let app = TestApp::new().await;
        seed(&app).await;
        tool(&app, "create_space", json!({"name": "Rust"})).await;
        tool(&app, "create_space", json!({"name": "Cooking"})).await;

        let t = tool(
            &app,
            "create_task",
            json!({"title": "Read the book", "spaces": ["rust"]}),
        )
        .await;
        assert_eq!(t["spaces"], json!(["Rust"]));
        let edit = async |set: Value| tool(&app, "update_task", set).await["spaces"].clone();
        // One more, one off, and none.
        assert_eq!(
            edit(json!({"id": "00000004", "add_spaces": ["Cooking"]})).await,
            json!(["Rust", "Cooking"])
        );
        assert_eq!(
            edit(json!({"id": "00000004", "remove_spaces": ["Rust"]})).await,
            json!(["Cooking"])
        );
        assert_eq!(
            edit(json!({"id": "00000004", "spaces": []})).await,
            json!([])
        );

        let p = tool(
            &app,
            "update_topic",
            json!({"topic": "Launch", "spaces": ["Rust"]}),
        )
        .await;
        assert_eq!(p["spaces"], json!(["Rust"]));
        // A task in the topic is in its spaces, and in any put on by hand.
        assert_eq!(
            edit(json!({"id": "00000001", "spaces": ["Cooking"]})).await,
            json!(["Rust", "Cooking"])
        );
        let both = tool(&app, "list_tasks", json!({"space": "Cooking"})).await;
        assert_eq!(items(&both, "tasks")[0]["id"], "00000001");
        // The topic's own stays on; only the other comes off.
        assert_eq!(
            edit(json!({"id": "00000001", "remove_spaces": ["Rust", "Cooking"]})).await,
            json!(["Rust"])
        );
        let e = tool_error(
            &app,
            "update_topic",
            json!({"topic": "Launch", "remove_spaces": ["Rust"]}),
        )
        .await;
        assert!(e.contains("at least one space"), "{e}");
        let p = tool(
            &app,
            "update_topic",
            json!({"topic": "Launch", "add_spaces": ["Cooking"], "remove_spaces": ["Rust"]}),
        )
        .await;
        assert_eq!(p["spaces"], json!(["Cooking"]));

        tool(
            &app,
            "create_habit",
            json!({"name": "Cook dinner", "space": "Cooking"}),
        )
        .await;
        let all = tool(&app, "list_spaces", json!({})).await;
        let cooking = all["spaces"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["name"] == "Cooking")
            .unwrap()
            .clone();
        assert_eq!(cooking["habits"], 1);

        let msg = tool_error(
            &app,
            "create_task",
            json!({"title": "x", "spaces": ["Chess"]}),
        )
        .await;
        assert!(msg.contains("no space"), "{msg}");
    }

    #[tokio::test]
    async fn limited_agents_see_only_their_spaces() {
        let mut app = TestApp::with_proxy().await;
        app.router = app.router.layer(axum::Extension(
            "n8n=Personal;Claude=*"
                .parse::<crate::mcp::AgentSpaces>()
                .unwrap(),
        ));
        seed(&app).await;
        let text = |r: &Value| -> Value {
            serde_json::from_str(r["content"][0]["text"].as_str().unwrap())
                .unwrap_or_else(|_| r["content"][0]["text"].clone())
        };
        let r = tool_as(&app, "n8n", "list_spaces", json!({})).await;
        let spaces = text(&r)["spaces"].clone();
        assert_eq!(spaces.as_array().unwrap().len(), 1, "{r}");
        assert_eq!(spaces[0]["name"], "Personal");
        // What it adds goes there without saying so.
        let r = tool_as(&app, "n8n", "create_topic", json!({"name": "Parser"})).await;
        assert_eq!(text(&r)["spaces"], json!(["Personal"]), "{r}");
        for (name, args) in [
            ("create_space", json!({"name": "Chess"})),
            (
                "update_space",
                json!({"space": "Personal", "name": "Everything"}),
            ),
            ("create_task", json!({"title": "x", "spaces": ["Work"]})),
            ("create_topic", json!({"name": "x", "spaces": ["Work"]})),
            (
                "remove_space",
                json!({"space": "Personal", "delete_contents": true}),
            ),
            ("remove_space", json!({"space": "Work", "restore": true})),
            ("make_space_from_topic", json!({"topic": "Parser"})),
        ] {
            let r = tool_as(&app, "n8n", name, args.clone()).await;
            assert_eq!(r["isError"], true, "{name} {args}: {r}");
        }
        let r = tool_as(&app, "Claude", "list_spaces", json!({})).await;
        assert_eq!(text(&r)["spaces"].as_array().unwrap().len(), 2);
    }

    /// Home and Garden; Shed in both, Beds and a loose task and a note in
    /// Garden alone, a task in Shed put in Garden by hand, and a habit.
    async fn seed_garden(app: &TestApp) {
        for name in ["Home", "Garden"] {
            tool(
                app,
                "create_space",
                json!({"name": name, "state": "active"}),
            )
            .await;
        }
        for (name, spaces) in [
            ("Shed", json!(["Home", "Garden"])),
            ("Beds", json!(["Garden"])),
        ] {
            tool(app, "create_topic", json!({"name": name, "spaces": spaces})).await;
        }
        for task in [
            json!({"title": "Dig", "topic": "Beds"}),
            json!({"title": "Mow", "spaces": ["Garden"]}),
            json!({"title": "Seed list", "spaces": ["Garden"], "kind": "note"}),
            json!({"title": "Both", "spaces": ["Garden", "Home"]}),
        ] {
            tool(app, "create_task", task).await;
        }
        tool(
            app,
            "create_habit",
            json!({"name": "Water", "space": "Garden"}),
        )
        .await;
    }

    async fn spaces_of(app: &TestApp, title: &str) -> Value {
        let args = json!({"query": title, "status": "all", "kind": "all"});
        let found = tool(app, "list_tasks", args).await;
        let task = items(&found, "tasks").pop();
        task.map_or(Value::Null, |t| {
            t.get("spaces").cloned().unwrap_or(json!([]))
        })
    }

    #[tokio::test]
    async fn a_removed_space_says_where_its_work_goes() {
        let app = TestApp::new().await;
        seed_garden(&app).await;
        let msg = tool_error(&app, "remove_space", json!({"space": "Garden"})).await;
        assert!(
            msg.contains("1 topic (Beds) and 2 tasks (Mow, Seed list) in no other space"),
            "{msg}"
        );
        for (args, why) in [
            (json!({"space": "Gard", "move_to": "Home"}), "whole name"),
            (
                json!({"space": "Garden", "move_to": "Home", "delete_contents": true}),
                "not both",
            ),
            (
                json!({"space": "Garden", "move_to": "Garden"}),
                "being deleted",
            ),
            (json!({"space": "Garden", "move_to": "Chess"}), "no space"),
        ] {
            let msg = tool_error(&app, "remove_space", args).await;
            assert!(msg.contains(why), "{msg}");
        }
        let out = tool(
            &app,
            "remove_space",
            json!({"space": "garden", "move_to": "Home"}),
        )
        .await;
        assert_eq!(out["deleted"], "Garden");
        assert_eq!(out["moved_to"], "Home");
        assert_eq!(out["moved"], json!({"topics": 1, "tasks": 2}));
        let topics = tool(&app, "list_topics", json!({})).await;
        for t in items(&topics, "topics") {
            assert_eq!(t["spaces"], json!(["Home"]), "{t}");
        }
        for title in ["Dig", "Mow", "Seed list", "Both"] {
            assert_eq!(spaces_of(&app, title).await, json!(["Home"]), "{title}");
        }
        let habits = tool(&app, "list_habits", json!({})).await;
        assert_eq!(habits["habits"][0]["space"], "Home", "{habits}");
        // With nothing of its own left to place, there's nothing to ask.
        tool(&app, "create_space", json!({"name": "Empty"})).await;
        tool(&app, "remove_space", json!({"space": "Empty"})).await;
    }

    #[tokio::test]
    async fn a_space_can_take_its_own_work_along() {
        let app = TestApp::new().await;
        seed_garden(&app).await;
        let args = json!({"space": "Garden", "delete_contents": true});
        let out = tool(&app, "remove_space", args).await;
        assert_eq!(out["deleted_with_it"], json!({"topics": 1, "tasks": 3}));
        for title in ["Dig", "Mow", "Seed list"] {
            assert_eq!(spaces_of(&app, title).await, Value::Null, "{title}");
        }
        assert_eq!(spaces_of(&app, "Both").await, json!(["Home"]));
        let topics = tool(&app, "list_topics", json!({})).await;
        assert_eq!(items(&topics, "topics").len(), 1);
        assert_eq!(topics["topics"][0]["spaces"], json!(["Home"]));
        let habits = tool(&app, "list_habits", json!({})).await;
        assert!(habits["habits"][0].get("space").is_none(), "{habits}");
    }

    /// Everything live that he'd see, without the times rows were written.
    async fn everything(app: &TestApp) -> Vec<String> {
        app.engine
            .db
            .call(|c| {
                let mut out = Vec::new();
                for (table, cols) in [
                    ("spaces", "id, name, state, removed"),
                    ("topics", "id, name, space_id, status, position"),
                    (
                        "tasks",
                        "id, title, space_id, topic_id, parent_id, status, position, archived_at",
                    ),
                    ("habits", "id, name, space_id"),
                    ("spaceitems", "id, space_id, topic_id, task_id"),
                    ("canvases", "id, space_id, topic_id"),
                    ("placements", "id, canvas_id, task_id, rect"),
                    ("frames", "id, canvas_id, name, rect"),
                    ("links", "id, from_id, to_id, kind"),
                    ("checkitems", "id, task_id, text, done"),
                    ("timeentries", "id, task_id, started_at, ended_at"),
                    ("checkins", "id, habit_id, date, count"),
                ] {
                    let sql = format!(
                        "SELECT json_array('{table}', {cols}) FROM {table} WHERE deleted = 0 ORDER BY id"
                    );
                    let mut q = c.prepare(&sql)?;
                    for row in q.query_map([], |r| r.get(0))? {
                        out.push(row?);
                    }
                }
                Ok(out)
            })
            .await
            .unwrap()
    }

    /// Fails with only the rows that differ.
    #[track_caller]
    fn assert_same(now: &[String], before: &[String]) {
        let only = |a: &[String], b: &[String]| -> Vec<String> {
            a.iter().filter(|r| !b.contains(r)).cloned().collect()
        };
        assert_eq!((only(now, before), only(before, now)), (vec![], vec![]));
    }

    /// [`seed_garden`], with work on its canvas, links, a checklist, time, a
    /// subtask, a check-in, and a topic whose main space is a closed one.
    async fn full_garden(app: &TestApp) {
        seed_garden(app).await;
        let old = json!({"name": "Old house", "state": "active"});
        tool(app, "create_space", old).await;
        for topic in [
            json!({"name": "Fence", "spaces": ["Old house", "Garden", "Home"]}),
            json!({"name": "Pots", "spaces": ["Garden", "Home"]}),
        ] {
            tool(app, "create_topic", topic).await;
        }
        let close = json!({"space": "Old house", "state": "closed"});
        tool(app, "update_space", close).await;
        // In Beds, and put in Home by hand.
        let task = json!({"title": "Plan", "topic": "Beds", "spaces": ["Home"]});
        tool(app, "create_task", task).await;
        let (dig, mow, both) = (
            id_of(app, "Dig").await,
            id_of(app, "Mow").await,
            id_of(app, "Both").await,
        );
        let sub = json!({"title": "Edges", "parent": mow});
        tool(app, "create_task", sub).await;
        let frame = json!({"space": "Garden", "name": "Spring", "tasks": [mow, both]});
        tool(app, "create_frame", frame).await;
        tool(
            app,
            "place_on_canvas",
            json!({"topic": "Beds", "task": dig}),
        )
        .await;
        let link = json!({"from": mow, "to": dig, "kind": "blocks"});
        tool(app, "link_tasks", link).await;
        let items = json!({"id": mow, "items": ["Fuel", "Blade"]});
        tool(app, "add_checklist_items", items).await;
        tool(app, "log_time", json!({"id": mow, "minutes": 20})).await;
        tool(app, "check_in", json!({"habit": "Water", "action": "done"})).await;
    }

    async fn id_of(app: &TestApp, title: &str) -> String {
        let args = json!({"query": title, "status": "all", "kind": "all"});
        let found = tool(app, "list_tasks", args).await;
        items(&found, "tasks")[0]["id"].as_str().unwrap().to_owned()
    }

    #[tokio::test]
    async fn a_deleted_space_comes_back_whole() {
        for gone in [
            json!({"space": "Garden", "delete_contents": true}),
            json!({"space": "Garden", "move_to": "Home"}),
            json!({"space": "Garden", "move_to": "Old house"}),
        ] {
            let app = TestApp::new().await;
            full_garden(&app).await;
            let before = everything(&app).await;
            tool(&app, "remove_space", gone.clone()).await;
            assert_ne!(everything(&app).await, before);
            let back = json!({"space": "garden", "restore": true});
            let out = tool(&app, "remove_space", back.clone()).await;
            assert_eq!(out["name"], "Garden", "{gone}: {out}");
            assert!(out.get("left").is_none(), "{gone}: {out}");
            assert_eq!(out["restored"]["topics"], 4, "{gone}: {out}");
            assert_eq!(out["restored"]["habits"], 1, "{gone}: {out}");
            assert_same(&everything(&app).await, &before);
            let msg = tool_error(&app, "remove_space", back).await;
            assert_eq!(msg, "no deleted space \"garden\"");
        }
    }

    #[tokio::test]
    async fn undoing_a_delete_leaves_what_he_did_since() {
        let app = TestApp::new().await;
        full_garden(&app).await;
        tool(&app, "create_space", json!({"name": "Trips"})).await;
        let (mow, both, seeds) = (
            id_of(&app, "Mow").await,
            id_of(&app, "Both").await,
            id_of(&app, "Seed list").await,
        );
        let gone = json!({"space": "Garden", "move_to": "Home"});
        tool(&app, "remove_space", gone).await;
        // Moved on, worked on, deleted.
        for (name, args) in [
            ("update_task", json!({"id": mow, "spaces": ["Trips"]})),
            (
                "update_task",
                json!({"id": both, "title": "Both of us", "status": "done"}),
            ),
            ("delete_task", json!({"id": seeds})),
            (
                "update_topic",
                json!({"topic": "Beds", "spaces": ["Trips"]}),
            ),
            ("place_on_canvas", json!({"space": "Home", "task": both})),
        ] {
            tool(&app, name, args).await;
        }
        let taken = json!({"name": "Garden"});
        tool(&app, "create_space", taken).await;
        let back = json!({"space": "Garden", "restore": true});
        let msg = tool_error(&app, "remove_space", back.clone()).await;
        assert!(msg.contains("rename that one first"), "{msg}");
        let other = json!({"space": "Garden", "name": "Yard"});
        tool(&app, "update_space", other).await;

        let out = tool(&app, "remove_space", back).await;
        assert_eq!(out["left"], json!(["Beds", "Mow"]), "{out}");
        assert_eq!(spaces_of(&app, "Mow").await, json!(["Trips"]));
        assert_eq!(spaces_of(&app, "Dig").await, json!(["Trips"]), "in Beds");
        let task = tool(&app, "get_task", json!({"id": both})).await;
        assert_eq!(task["title"], "Both of us");
        assert_eq!(task["status"], "done");
        assert_eq!(task["spaces"], json!(["Garden", "Home"]));
        assert_eq!(
            spaces_of(&app, "Seed list").await,
            Value::Null,
            "still gone"
        );
        tool(&app, "delete_task", json!({"id": seeds, "restore": true})).await;
        assert_eq!(spaces_of(&app, "Seed list").await, json!(["Garden"]));
    }

    #[tokio::test]
    async fn deletes_come_undone_one_after_the_other() {
        let app = TestApp::new().await;
        full_garden(&app).await;
        tool(&app, "create_space", json!({"name": "Trips"})).await;
        let before = everything(&app).await;
        for gone in [
            json!({"space": "Garden", "move_to": "Trips"}),
            json!({"space": "Trips", "delete_contents": true}),
        ] {
            tool(&app, "remove_space", gone).await;
        }
        for space in ["Trips", "Garden"] {
            let back = json!({"space": space, "restore": true});
            let out = tool(&app, "remove_space", back).await;
            assert!(out.get("left").is_none(), "{out}");
        }
        assert_same(&everything(&app).await, &before);
    }

    #[tokio::test]
    async fn work_brought_back_by_itself_doesnt_stop_the_rest() {
        let app = TestApp::new().await;
        full_garden(&app).await;
        let (dig, mow) = (id_of(&app, "Dig").await, id_of(&app, "Mow").await);
        // A task whose topic is gone sits in the space by itself; the topic
        // then comes back, and takes it.
        let topic = json!({"name": "Hedge", "spaces": ["Home"]});
        tool(&app, "create_topic", topic).await;
        let task = json!({"title": "Trim", "topic": "Hedge"});
        tool(&app, "create_task", task).await;
        tool(&app, "delete_topic", json!({"topic": "Hedge"})).await;
        let trim = id_of(&app, "Trim").await;
        let put = json!({"id": trim, "spaces": ["Garden"]});
        tool(&app, "update_task", put).await;
        let gone = json!({"space": "Garden", "delete_contents": true});
        tool(&app, "remove_space", gone).await;
        for (name, args) in [
            ("delete_topic", json!({"topic": "Hedge", "restore": true})),
            ("delete_task", json!({"id": trim, "restore": true})),
            // Back, and then deleted again on purpose.
            ("delete_task", json!({"id": mow, "restore": true})),
            ("delete_task", json!({"id": mow})),
        ] {
            tool(&app, name, args).await;
        }
        let back = json!({"space": "Garden", "restore": true});
        tool(&app, "remove_space", back).await;
        assert_eq!(spaces_of(&app, "Mow").await, Value::Null);
        assert_eq!(spaces_of(&app, "Dig").await, json!(["Garden"]));
        let task = tool(&app, "get_task", json!({"id": dig})).await;
        assert_eq!(task["topic"], "Beds");
        assert_ne!(spaces_of(&app, "Trim").await, Value::Null);
    }

    #[tokio::test]
    async fn the_api_brings_a_space_back_too() {
        let app = TestApp::new().await;
        full_garden(&app).await;
        let before = everything(&app).await;
        let all = tool(&app, "list_spaces", json!({})).await;
        let garden = items(&all, "spaces")
            .into_iter()
            .find(|s| s["name"] == "Garden")
            .unwrap();
        let uri = format!("/api/v2/spaces/{}", garden["id"].as_str().unwrap());
        let gone = format!("{uri}?delete_contents=true");
        let (status, out) = app.request_with(Method::DELETE, &gone, None, &ME).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{out}");
        let body = Some(json!({"deleted": false}));
        let (status, out) = app.request_with(Method::PATCH, &uri, body, &ME).await;
        assert_eq!(status, StatusCode::OK, "{out}");
        assert_same(&everything(&app).await, &before);
    }

    #[tokio::test]
    async fn a_topic_becomes_a_space_with_its_work_and_canvas() {
        let app = TestApp::new().await;
        seed(&app).await;
        let set = json!({"topic": "Launch", "description": "Ship it", "color": "pink"});
        tool(&app, "update_topic", set).await;
        let more = json!({"id": "00000001", "add_spaces": ["Personal"]});
        tool(&app, "update_task", more).await;
        let frame =
            json!({"topic": "Launch", "name": "Now", "lane": "backlog", "tasks": ["00000001"]});
        tool(&app, "create_frame", frame).await;
        let was = tool(&app, "get_canvas", json!({"topic": "Launch"})).await;

        let s = tool(&app, "make_space_from_topic", json!({"topic": "Launch"})).await;
        assert_eq!(
            (&s["name"], &s["notes"], &s["color"], &s["state"]),
            (
                &json!("Launch"),
                &json!("Ship it"),
                &json!("pink"),
                &json!("active")
            )
        );
        let topics = tool(&app, "list_topics", json!({})).await;
        assert_eq!(topics["topics"], json!([]));
        let task = tool(&app, "get_task", json!({"id": "00000001"})).await;
        assert_eq!(task["spaces"], json!(["Launch", "Personal"]), "{task}");
        assert!(task.get("topic").is_none(), "{task}");
        let now = tool(&app, "get_canvas", json!({"space": "Launch"})).await;
        assert_eq!(now["frames"][0]["name"], "Now");
        assert_eq!(
            now["frames"][0]["cards"], was["frames"][0]["cards"],
            "{now}"
        );

        tool(
            &app,
            "create_topic",
            json!({"name": "Work", "spaces": ["Work"]}),
        )
        .await;
        let msg = tool_error(&app, "make_space_from_topic", json!({"topic": "Work"})).await;
        assert!(msg.contains("already exists"), "{msg}");
    }
}
