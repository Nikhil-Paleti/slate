//! Tools for interests: the things Nikhil keeps coming back to, each with
//! its projects, tasks and habits across spaces.
//!
//! An interest has no space, so an agent limited to some spaces sees only
//! the interests that reach them, and can't make or change interests.

use serde_json::{Value, json};

use super::names::Names;
use super::tools::{Ctx, ToolError, ToolResult};
use super::write::in_write;
use crate::engine::LocalWriter;
use crate::interests;
use crate::model::{Entity, HABIT_COLORS};
use crate::rest::{self, Fields};

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// An area's states as agents know them. In the data, closed is `archived`.
const AREA_STATES: &[&str] = &["active", "someday", "closed"];

fn stored_state(state: &str) -> &str {
    if state == "closed" { "archived" } else { state }
}

pub fn list_interests_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "state": { "type": "string", "enum": AREA_STATES, "description": "Only this state. Default: all but closed." }
        },
        "additionalProperties": false
    })
}

fn fields_schema(required: &[&str], with_interest: bool) -> Value {
    let mut props = json!({
        "name": { "type": "string" },
        "why": { "type": "string", "description": "One line on why it matters to the owner." },
        "notes": { "type": "string", "description": "Markdown." },
        "state": { "type": "string", "enum": AREA_STATES, "description": "active (any number; its budget counts in each space's week, which get_context shows), someday (parked) or closed (finished with: it leaves lists with what's in no other open area, all of it as it was when the area is active again)." },
        "color": { "type": "string", "enum": HABIT_COLORS },
        "icon": { "type": "string", "description": "A mica icon name, like cpu or camera." }
    });
    if with_interest {
        props["area"] = json!({ "type": "string", "description": "The area's name or id." });
        props["name"] = json!({ "type": "string", "description": "A new name." });
    }
    json!({
        "type": "object",
        "properties": props,
        "required": required,
        "additionalProperties": false
    })
}

pub fn create_interest_schema() -> Value {
    fields_schema(&["name"], false)
}

pub fn update_interest_schema() -> Value {
    fields_schema(&["area"], true)
}

/// An interest as an agent sees it: short, in minutes and days.
fn short(i: &Value, now: i64) -> Value {
    let next = &i["next_task"];
    json!({
        "id": i["id"],
        "name": i["name"],
        "why": i["why"],
        "state": if i["state"] == "archived" { json!("closed") } else { i["state"].clone() },
        "spaces": i["spaces"],
        "next_step": match (next["identifier"].as_str(), next["title"].as_str()) {
            (Some(id), Some(t)) => json!(format!("{id} {t}")),
            (None, Some(t)) => json!(t),
            _ => Value::Null,
        },
        "open_tasks": i["counts"]["open_tasks"],
        "open_notes": i["counts"]["open_notes"],
        "topics": i["counts"]["projects"],
        "habits": i["counts"]["habits"],
        "budget": i["budget_by_key"],
        "minutes_this_week": i["time"]["week_ms"].as_i64().unwrap_or(0) / 60_000,
        "minutes_total": i["time"]["total_ms"].as_i64().unwrap_or(0) / 60_000,
        "days_since_active": i["last_active_at"].as_i64().map(|t| (now - t).max(0) / DAY_MS),
    })
}

fn now_ms() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

/// Whether a limited agent may see this interest: it reaches one of its spaces.
fn visible(ctx: &Ctx<'_>, i: &Value) -> bool {
    let Some(only) = &ctx.spaces else {
        return true;
    };
    i["spaces"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .any(|k| only.iter().any(|o| o.eq_ignore_ascii_case(k)))
}

fn refuse_limited(ctx: &Ctx<'_>) -> Result<(), ToolError> {
    match ctx.spaces {
        Some(_) => Err(ToolError(
            "areas span spaces, so only an agent with every space can change them".into(),
        )),
        None => Ok(()),
    }
}

/// The schema of the `area` argument other tools take.
pub fn link_schema(what: &str) -> Value {
    json!({ "type": ["string", "null"], "description": format!(
        "Area name or id (see list_areas) this {what} belongs to, or null for none."
    ) })
}

/// The schema of the `areas` argument: every area a topic or a task is in.
pub fn areas_schema(what: &str) -> Value {
    json!({ "type": ["array", "null"], "items": { "type": "string" }, "description": format!(
        "Area names or ids (see list_areas), the main one first: {what}"
    ) })
}

/// The ids of the areas an argument names, in its order. An agent limited to
/// some spaces can use only the areas that reach them.
pub fn area_ids(
    c: &rusqlite::Connection,
    names: &Names,
    arg: &Value,
    field: &str,
) -> Result<Vec<String>, ToolError> {
    let bad = || ToolError(format!("{field} is a list of area names"));
    let given = match arg {
        Value::Null => return Ok(Vec::new()),
        Value::Array(a) => a,
        _ => return Err(bad()),
    };
    let mut ids = Vec::new();
    for name in given {
        let name = name.as_str().ok_or_else(bad)?;
        let id = interests::resolve(c, name)?.map_err(ToolError)?;
        if names.limited {
            let area = interests::read(c, &id)?.unwrap_or(Value::Null);
            let reaches = area["spaces"].as_array().is_some_and(|keys| {
                keys.iter()
                    .any(|k| names.spaces.iter().any(|s| k == s.key.as_str()))
            });
            if !reaches {
                return Err(ToolError(format!("no area {name:?}; see list_areas")));
            }
        }
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    Ok(ids)
}

/// Works `add_areas` and `remove_areas` into the `areas` to write, starting
/// from the ones given or else the ones it's in now.
pub fn add_and_remove(
    c: &rusqlite::Connection,
    names: &Names,
    args: &Value,
    now: &Value,
    f: &mut Fields,
) -> Result<(), ToolError> {
    let add = area_ids(c, names, &args["add_areas"], "add_areas")?;
    let remove = area_ids(c, names, &args["remove_areas"], "remove_areas")?;
    if add.is_empty() && remove.is_empty() {
        return Ok(());
    }
    let from = f.get("areas").unwrap_or(now);
    let mut ids: Vec<String> = serde_json::from_value(from.clone()).unwrap_or_default();
    ids.extend(add);
    ids.retain(|i| !remove.contains(i));
    f.insert("areas".into(), json!(ids));
    Ok(())
}

/// Turns an `area` argument into an `interest_id` value: an id, or null.
/// An agent limited to some spaces can't link to interests it can't see.
pub fn link(c: &rusqlite::Connection, limited: bool, arg: &Value) -> Result<Value, ToolError> {
    if limited {
        return Err(ToolError(
            "areas span spaces, so only an agent with every space can link them".into(),
        ));
    }
    match arg {
        Value::Null => Ok(Value::Null),
        Value::String(name) => interests::resolve(c, name)
            .map_err(|e| ToolError(e.to_string()))?
            .map(Value::from)
            .map_err(ToolError),
        _ => Err(ToolError("area must be a name or null".into())),
    }
}

/// `list_interests`.
pub async fn list_interests(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let state = args["state"].as_str().map(|s| stored_state(s).to_owned());
    let rows = ctx
        .engine
        .db
        .call(move |c| Ok(interests::list(c, state.as_deref())?))
        .await?;
    let all_states = args["state"].is_null();
    let now = now_ms();
    let out: Vec<Value> = rows
        .iter()
        .filter(|i| !(all_states && i["state"] == "archived"))
        .filter(|i| visible(ctx, i))
        .map(|i| short(i, now))
        .collect();
    let active = rows.iter().filter(|i| i["state"] == "active").count();
    Ok(json!({ "areas": out, "active": active }))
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
    ctx.engine
        .db
        .call(move |c| Ok(interest_view(c, &id)))
        .await?
}

/// One interest as the interest tools answer.
pub fn interest_view(c: &rusqlite::Connection, id: &str) -> ToolResult {
    let i = interests::read(c, id)?.ok_or_else(|| ToolError("no such area".into()))?;
    Ok(short(&i, now_ms()))
}

pub(super) fn refuse_limited_names(names: &Names) -> Result<(), ToolError> {
    match names.limited {
        true => Err(ToolError(
            "areas span spaces, so only an agent with every space can change them".into(),
        )),
        false => Ok(()),
    }
}

/// `create_interest` inside an open write: the new interest's id. New ones
/// start as someday.
pub fn create_interest_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<String, ToolError> {
    refuse_limited_names(names)?;
    let mut f = fields(args)?;
    let Some(name) = f.get("name").and_then(Value::as_str) else {
        return Err(ToolError("name is required".into()));
    };
    if interests::named(w.tx(), name)?.is_some() {
        return Err(ToolError(format!("an area {name:?} already exists")));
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
    rest::insert_in(w, Entity::Interest, &id, fields)?;
    Ok(id)
}

/// `update_interest` inside an open write: the interest's id.
pub fn update_interest_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<String, ToolError> {
    refuse_limited_names(names)?;
    let which = args["area"].as_str().unwrap_or_default();
    let id = interests::resolve(w.tx(), which)?.map_err(ToolError)?;
    let f = fields(args)?;
    if f.is_empty() {
        return Err(ToolError("nothing to change".into()));
    }
    rest::update_in(w, Entity::Interest, &id, f)?;
    Ok(id)
}

/// `create_interest`.
pub async fn create_interest(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    refuse_limited(ctx)?;
    let id = in_write(ctx, move |w, names| create_interest_in(w, names, &args)).await?;
    show(ctx, id).await
}

/// `update_interest`.
pub async fn update_interest(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    refuse_limited(ctx)?;
    let id = in_write(ctx, move |w, names| update_interest_in(w, names, &args)).await?;
    show(ctx, id).await
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{ME, flat, seed, tool, tool_as, tool_error};
    use crate::testutil::TestApp;
    use axum::http::{Method, StatusCode};
    use serde_json::{Value, json};

    #[tokio::test]
    async fn interests_over_mcp() {
        let app = TestApp::new().await;
        seed(&app).await;
        let rl = tool(
            &app,
            "create_area",
            json!({"name": "RL", "why": "Better policies at work"}),
        )
        .await;
        assert_eq!(rl["state"], "someday");
        assert_eq!(rl["next_step"], Value::Null);
        let msg = tool_error(&app, "create_area", json!({"name": "rl"})).await;
        assert!(msg.contains("already"), "{msg}");

        // Link the Launch project; its open task becomes the next step.
        let (status, _) = app
            .request_with(
                Method::PATCH,
                "/api/projects/launch",
                Some(json!({"interest_id": rl["id"]})),
                &ME,
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        let rl = tool(
            &app,
            "update_area",
            json!({"area": "RL", "state": "active"}),
        )
        .await;
        assert_eq!(rl["state"], "active");
        assert_eq!(rl["spaces"], json!(["WRK"]));
        assert_eq!(rl["next_step"], "WRK-1 Fix login bug");
        assert_eq!(rl["open_tasks"], 1);

        for name in ["Rust", "Kernels", "Bazel"] {
            tool(
                &app,
                "create_area",
                json!({"name": name, "state": "active"}),
            )
            .await;
        }
        // A fifth active one is fine: his hours, not a count, are the limit.
        let pb = tool(
            &app,
            "create_area",
            json!({"name": "Pickleball", "state": "active"}),
        )
        .await;
        assert_eq!(pb["state"], "active");
        tool(
            &app,
            "update_area",
            json!({"area": "Bazel", "state": "closed"}),
        )
        .await;

        let all = tool(&app, "list_areas", json!({})).await;
        assert_eq!(all["active"], 4);
        let names: Vec<&str> = all["areas"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            ["RL", "Rust", "Kernels", "Pickleball"],
            "closed left out"
        );
        // The old name for closed still works.
        for state in ["closed", "archived"] {
            let closed = tool(&app, "list_areas", json!({ "state": state })).await;
            assert_eq!(closed["areas"][0]["name"], "Bazel");
            assert_eq!(closed["areas"][0]["state"], "closed");
        }
    }

    #[tokio::test]
    async fn interests_by_whole_name_or_a_unique_start() {
        let app = TestApp::new().await;
        seed(&app).await;
        tool(&app, "create_area", json!({"name": "Rust"})).await;
        tool(&app, "create_area", json!({"name": "Rust embedded"})).await;
        tool(&app, "create_area", json!({"name": "Cooking"})).await;
        let link = |name: &'static str| {
            let app = &app;
            async move {
                tool(
                    app,
                    "create_task",
                    json!({"space": "PER", "title": format!("For {name}"), "areas": [name]}),
                )
                .await["areas"][0]
                    .clone()
            }
        };
        assert_eq!(link("rust").await, "Rust", "the whole name wins");
        assert_eq!(link("rust-emb").await, "Rust embedded");
        assert_eq!(link("cook").await, "Cooking");
        let err = tool_error(
            &app,
            "create_task",
            json!({"space": "PER", "title": "Which one", "areas": ["ru"]}),
        )
        .await;
        assert!(err.contains("\"Rust\" or \"Rust embedded\""), "{err}");
        // Two of one name are never picked between.
        app.post("/api/interests", json!({"id": "dup", "name": "cooking"}))
            .await;
        let err = tool_error(
            &app,
            "update_area",
            json!({"area": "Cooking", "why": "dinner"}),
        )
        .await;
        assert!(err.contains("could be the area"), "{err}");
        let err = tool_error(&app, "create_area", json!({"name": "rust"})).await;
        assert!(err.contains("already exists"), "{err}");
    }

    #[tokio::test]
    async fn tasks_projects_and_habits_link_to_interests() {
        let app = TestApp::new().await;
        seed(&app).await;
        tool(&app, "create_area", json!({"name": "Rust"})).await;
        tool(&app, "create_area", json!({"name": "Cooking"})).await;

        let t = tool(
            &app,
            "create_task",
            json!({"space": "PER", "title": "Read the book", "areas": ["rust"]}),
        )
        .await;
        assert_eq!(t["areas"], json!(["Rust"]));
        let edit = async |set: Value| tool(&app, "update_task", set).await["areas"].clone();
        // One more, one off, and none.
        assert_eq!(
            edit(json!({"id": "PER-2", "add_areas": ["Cooking"]})).await,
            json!(["Rust", "Cooking"])
        );
        assert_eq!(
            edit(json!({"id": "PER-2", "remove_areas": ["Rust"]})).await,
            json!(["Cooking"])
        );
        assert_eq!(edit(json!({"id": "PER-2", "areas": []})).await, json!([]));

        let p = tool(
            &app,
            "update_topic",
            json!({"topic": "Launch", "areas": ["Rust"]}),
        )
        .await;
        assert_eq!(p["areas"], json!(["Rust"]));
        // A task in the topic is in its areas, and in any put on by hand.
        assert_eq!(
            edit(json!({"id": "WRK-1", "areas": ["Cooking"]})).await,
            json!(["Rust", "Cooking"])
        );
        let both = tool(&app, "list_tasks", json!({"area": "Cooking"})).await;
        assert_eq!(flat(&both, "tasks")[0]["id"], "WRK-1");
        // The topic's own stays on; only the other comes off.
        assert_eq!(
            edit(json!({"id": "WRK-1", "remove_areas": ["Rust", "Cooking"]})).await,
            json!(["Rust"])
        );
        let e = tool_error(
            &app,
            "update_topic",
            json!({"topic": "Launch", "remove_areas": ["Rust"]}),
        )
        .await;
        assert!(e.contains("at least one area"), "{e}");
        let p = tool(
            &app,
            "update_topic",
            json!({"topic": "Launch", "add_areas": ["Cooking"], "remove_areas": ["Rust"]}),
        )
        .await;
        assert_eq!(p["areas"], json!(["Cooking"]));

        tool(
            &app,
            "create_habit",
            json!({"space": "PER", "name": "Cook dinner", "area": "Cooking"}),
        )
        .await;
        let all = tool(&app, "list_areas", json!({})).await;
        let cooking = all["areas"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["name"] == "Cooking")
            .unwrap()
            .clone();
        assert_eq!(cooking["habits"], 1);
        assert_eq!(cooking["spaces"], json!(["WRK", "PER"]));

        let msg = tool_error(
            &app,
            "create_task",
            json!({"space": "PER", "title": "x", "areas": ["Chess"]}),
        )
        .await;
        assert!(msg.contains("no area"), "{msg}");
    }

    #[tokio::test]
    async fn limited_agents_see_interests_in_their_spaces() {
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
        let r = tool_as(&app, "Claude", "create_area", json!({"name": "Rust"})).await;
        let rust = text(&r)["id"].as_str().unwrap().to_owned();
        tool_as(&app, "Claude", "create_area", json!({"name": "Cooking"})).await;
        let (status, _) = app
            .request_with(
                Method::PATCH,
                "/api/projects/launch",
                Some(json!({"interest_id": rust})),
                &ME,
            )
            .await;
        assert_eq!(status, StatusCode::OK);

        let r = tool_as(&app, "n8n", "list_areas", json!({})).await;
        assert_eq!(text(&r)["areas"], json!([]), "Rust is only at work");
        // One it can see takes a new topic.
        let (status, _) = app
            .request_with(
                Method::PATCH,
                "/api/tasks/c",
                Some(json!({"interest_id": rust})),
                &ME,
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        let r = tool_as(
            &app,
            "n8n",
            "create_topic",
            json!({"space": "PER", "name": "Parser", "areas": ["Rust"]}),
        )
        .await;
        assert_eq!(text(&r)["areas"], json!(["Rust"]), "{r}");
        let r = tool_as(&app, "n8n", "create_area", json!({"name": "Chess"})).await;
        assert_eq!(r["isError"], true);
        let r = tool_as(
            &app,
            "n8n",
            "create_task",
            json!({"space": "PER", "title": "x", "areas": ["Cooking"]}),
        )
        .await;
        assert_eq!(r["isError"], true, "can't link what it can't see");
        let r = tool_as(&app, "Claude", "list_areas", json!({})).await;
        assert_eq!(text(&r)["areas"].as_array().unwrap().len(), 2);
    }
}
