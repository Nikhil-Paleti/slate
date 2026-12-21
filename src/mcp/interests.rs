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
use crate::model::{Entity, HABIT_COLORS, INTEREST_STATES};
use crate::rest::{self, Fields};

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

pub fn list_interests_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "state": { "type": "string", "enum": INTEREST_STATES, "description": "Only this state. Default: all but archived." }
        },
        "additionalProperties": false
    })
}

fn fields_schema(required: &[&str], with_interest: bool) -> Value {
    let mut props = json!({
        "name": { "type": "string" },
        "why": { "type": "string", "description": "One line on why it matters to the owner." },
        "notes": { "type": "string", "description": "Markdown." },
        "state": { "type": "string", "enum": INTEREST_STATES, "description": "active (any number; its budget counts in each space's week, which get_context shows), someday (parked) or archived." },
        "color": { "type": "string", "enum": HABIT_COLORS },
        "icon": { "type": "string", "description": "A mica icon name, like cpu or camera." }
    });
    if with_interest {
        props["interest"] =
            json!({ "type": "string", "description": "The interest's name or id." });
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
    fields_schema(&["interest"], true)
}

/// An interest as an agent sees it: short, in minutes and days.
fn short(i: &Value, now: i64) -> Value {
    let next = &i["next_task"];
    json!({
        "id": i["id"],
        "name": i["name"],
        "why": i["why"],
        "state": i["state"],
        "spaces": i["spaces"],
        "next_step": match (next["identifier"].as_str(), next["title"].as_str()) {
            (Some(id), Some(t)) => json!(format!("{id} {t}")),
            (None, Some(t)) => json!(t),
            _ => Value::Null,
        },
        "open_tasks": i["counts"]["open_tasks"],
        "open_notes": i["counts"]["open_notes"],
        "projects": i["counts"]["projects"],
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
            "interests span spaces, so only an agent with every space can change them".into(),
        )),
        None => Ok(()),
    }
}

/// The schema of the `interest` argument other tools take.
pub fn link_schema(what: &str) -> Value {
    json!({ "type": ["string", "null"], "description": format!(
        "Interest name or id (see list_interests) this {what} belongs to, or null for none."
    ) })
}

/// Turns an `interest` argument into an `interest_id` value: an id, or null.
/// An agent limited to some spaces can't link to interests it can't see.
pub fn link(c: &rusqlite::Connection, limited: bool, arg: &Value) -> Result<Value, ToolError> {
    if limited {
        return Err(ToolError(
            "interests span spaces, so only an agent with every space can link them".into(),
        ));
    }
    match arg {
        Value::Null => Ok(Value::Null),
        Value::String(name) => interests::resolve(c, name)
            .map_err(|e| ToolError(e.to_string()))?
            .map(Value::from)
            .map_err(ToolError),
        _ => Err(ToolError("interest must be a name or null".into())),
    }
}

/// `list_interests`.
pub async fn list_interests(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let state = args["state"].as_str().map(str::to_owned);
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
    Ok(json!({ "interests": out, "active": active }))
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
    let i = interests::read(c, id)?.ok_or_else(|| ToolError("no such interest".into()))?;
    Ok(short(&i, now_ms()))
}

pub(super) fn refuse_limited_names(names: &Names) -> Result<(), ToolError> {
    match names.limited {
        true => Err(ToolError(
            "interests span spaces, so only an agent with every space can change them".into(),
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
        return Err(ToolError(format!("an interest {name:?} already exists")));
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
    let which = args["interest"].as_str().unwrap_or_default();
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
    use crate::mcp::test::{ME, seed, tool, tool_as, tool_error};
    use crate::testutil::TestApp;
    use axum::http::{Method, StatusCode};
    use serde_json::{Value, json};

    #[tokio::test]
    async fn interests_over_mcp() {
        let app = TestApp::new().await;
        seed(&app).await;
        let rl = tool(
            &app,
            "create_interest",
            json!({"name": "RL", "why": "Better policies at work"}),
        )
        .await;
        assert_eq!(rl["state"], "someday");
        assert_eq!(rl["next_step"], Value::Null);
        let msg = tool_error(&app, "create_interest", json!({"name": "rl"})).await;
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
            "update_interest",
            json!({"interest": "RL", "state": "active"}),
        )
        .await;
        assert_eq!(rl["state"], "active");
        assert_eq!(rl["spaces"], json!(["WRK"]));
        assert_eq!(rl["next_step"], "WRK-1 Fix login bug");
        assert_eq!(rl["open_tasks"], 1);

        for name in ["Rust", "Kernels", "Bazel"] {
            tool(
                &app,
                "create_interest",
                json!({"name": name, "state": "active"}),
            )
            .await;
        }
        // A fifth active one is fine: his hours, not a count, are the limit.
        let pb = tool(
            &app,
            "create_interest",
            json!({"name": "Pickleball", "state": "active"}),
        )
        .await;
        assert_eq!(pb["state"], "active");
        tool(
            &app,
            "update_interest",
            json!({"interest": "Bazel", "state": "archived"}),
        )
        .await;

        let all = tool(&app, "list_interests", json!({})).await;
        assert_eq!(all["active"], 4);
        let names: Vec<&str> = all["interests"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            ["RL", "Rust", "Kernels", "Pickleball"],
            "archived left out"
        );
        let archived = tool(&app, "list_interests", json!({"state": "archived"})).await;
        assert_eq!(archived["interests"][0]["name"], "Bazel");
    }

    #[tokio::test]
    async fn interests_by_whole_name_or_a_unique_start() {
        let app = TestApp::new().await;
        seed(&app).await;
        tool(&app, "create_interest", json!({"name": "Rust"})).await;
        tool(&app, "create_interest", json!({"name": "Rust embedded"})).await;
        tool(&app, "create_interest", json!({"name": "Cooking"})).await;
        let link = |name: &'static str| {
            let app = &app;
            async move {
                tool(
                    app,
                    "create_task",
                    json!({"space": "PER", "title": format!("For {name}"), "interest": name}),
                )
                .await["interest"]
                    .clone()
            }
        };
        assert_eq!(link("rust").await, "Rust", "the whole name wins");
        assert_eq!(link("rust-emb").await, "Rust embedded");
        assert_eq!(link("cook").await, "Cooking");
        let err = tool_error(
            &app,
            "create_task",
            json!({"space": "PER", "title": "Which one", "interest": "ru"}),
        )
        .await;
        assert!(err.contains("\"Rust\" or \"Rust embedded\""), "{err}");
        // Two of one name are never picked between.
        app.post("/api/interests", json!({"id": "dup", "name": "cooking"}))
            .await;
        let err = tool_error(
            &app,
            "update_interest",
            json!({"interest": "Cooking", "why": "dinner"}),
        )
        .await;
        assert!(err.contains("could be the interest"), "{err}");
        let err = tool_error(&app, "create_interest", json!({"name": "rust"})).await;
        assert!(err.contains("already exists"), "{err}");
    }

    #[tokio::test]
    async fn tasks_projects_and_habits_link_to_interests() {
        let app = TestApp::new().await;
        seed(&app).await;
        tool(&app, "create_interest", json!({"name": "Rust"})).await;
        tool(&app, "create_interest", json!({"name": "Cooking"})).await;

        let t = tool(
            &app,
            "create_task",
            json!({"space": "PER", "title": "Read the book", "interest": "rust"}),
        )
        .await;
        assert_eq!(t["interest"], "Rust");
        let t = tool(
            &app,
            "update_task",
            json!({"id": t["id"], "interest": null}),
        )
        .await;
        assert!(t.get("interest").is_none(), "{t}");

        let p = tool(
            &app,
            "update_project",
            json!({"project": "Launch", "interest": "Rust"}),
        )
        .await;
        assert_eq!(p["interest"], "Rust");
        // A task in the project follows the project and can't name its own.
        let err = tool_error(
            &app,
            "update_task",
            json!({"id": "WRK-1", "interest": "Cooking"}),
        )
        .await;
        assert!(err.contains("takes its project's interest"), "{err}");
        let t = tool(&app, "get_task", json!({"id": "WRK-1"})).await;
        assert_eq!(t["interest"], "Rust");

        tool(
            &app,
            "create_habit",
            json!({"space": "PER", "name": "Cook dinner", "interest": "Cooking"}),
        )
        .await;
        let all = tool(&app, "list_interests", json!({})).await;
        let cooking = all["interests"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["name"] == "Cooking")
            .unwrap()
            .clone();
        assert_eq!(cooking["habits"], 1);
        assert_eq!(cooking["spaces"], json!(["PER"]));

        let msg = tool_error(
            &app,
            "create_task",
            json!({"space": "PER", "title": "x", "interest": "Chess"}),
        )
        .await;
        assert!(msg.contains("no interest"), "{msg}");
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
        let r = tool_as(&app, "Claude", "create_interest", json!({"name": "Rust"})).await;
        let rust = text(&r)["id"].as_str().unwrap().to_owned();
        tool_as(
            &app,
            "Claude",
            "create_interest",
            json!({"name": "Cooking"}),
        )
        .await;
        let (status, _) = app
            .request_with(
                Method::PATCH,
                "/api/projects/launch",
                Some(json!({"interest_id": rust})),
                &ME,
            )
            .await;
        assert_eq!(status, StatusCode::OK);

        let r = tool_as(&app, "n8n", "list_interests", json!({})).await;
        assert_eq!(text(&r)["interests"], json!([]), "Rust is only at work");
        let r = tool_as(&app, "n8n", "create_interest", json!({"name": "Chess"})).await;
        assert_eq!(r["isError"], true);
        let r = tool_as(
            &app,
            "n8n",
            "create_task",
            json!({"space": "PER", "title": "x", "interest": "Cooking"}),
        )
        .await;
        assert_eq!(r["isError"], true, "can't link what it can't see");
        let r = tool_as(&app, "Claude", "list_interests", json!({})).await;
        assert_eq!(text(&r)["interests"].as_array().unwrap().len(), 2);
    }
}
