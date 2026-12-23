//! Tools for habits: see how they're going, tick a day, add or change one.

use jiff::civil::Date;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};

use super::names::Names;
use super::tools::{Ctx, ToolError, ToolResult};
use super::write::in_write;
use crate::engine::LocalWriter;
use crate::habits::{self, Filter, Tick};
use crate::model::{Entity, HABIT_COLORS};
use crate::rest::{self, Fields};

const DATE: &str = "YYYY-MM-DD, today or yesterday. Default today (the owner's day, which \
ends at 4 AM).";

pub fn list_habits_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "date": { "type": "string", "description": DATE },
            "archived": { "type": "boolean", "description": "List paused habits instead. Default false." },
            "space": { "type": "string", "description": "Only the habits in this space: its name or id." },
            "history": { "type": "integer", "minimum": 1, "maximum": 400, "description": "Also list each habit's check-ins over this many days up to the date: only days ticked or skipped." }
        },
        "additionalProperties": false
    })
}

pub fn check_in_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "habit": { "type": "string", "description": "The habit's name (or the start of it) or id." },
            "action": {
                "type": "string",
                "enum": ["done", "skip", "undo"],
                "description": "done ticks the day (one more time, for habits done several times a day), \
                skip marks a planned day off that keeps the streak, undo clears the day."
            },
            "count": { "type": "integer", "minimum": 0, "description": "Set how many times it was done that day instead of adding one." },
            "date": { "type": "string", "description": DATE }
        },
        "required": ["habit", "action"],
        "additionalProperties": false
    })
}

/// The fields of a habit an agent sets.
fn habit_props() -> Value {
    json!({
        "name": { "type": "string" },
        "days": {
            "type": "array",
            "items": { "type": "string", "enum": ["mon", "tue", "wed", "thu", "fri", "sat", "sun"] },
            "description": "Only these weekdays; all seven is every day."
        },
        "per_week": { "type": "integer", "minimum": 1, "maximum": 7, "description": "Any this many days a week, instead of set days." },
        "target": { "type": "integer", "minimum": 1, "maximum": 99, "description": "Times a day that count as done." },
        "notes": { "type": "string", "description": "Markdown." },
        "color": {
            "type": "string",
            "enum": HABIT_COLORS,
            "description": "A color to keep with the habit. The app shows every habit in its theme."
        },
        "icon": {
            "type": "string",
            "description": "An icon name from the app's set, like book, dumbbell, drop, pen, music or moon. \
            \"\" for a plain dot."
        },
        "space": super::spaces::link_schema("habit")
    })
}

pub fn create_habit_schema() -> Value {
    json!({
        "type": "object",
        "properties": habit_props(),
        "required": ["name"],
        "additionalProperties": false
    })
}

pub fn update_habit_schema() -> Value {
    let mut props = habit_props();
    props["habit"] =
        json!({ "type": "string", "description": "The habit's name (or the start of it) or id." });
    props["name"] = json!({ "type": "string", "description": "A new name." });
    props["starts"] = json!({ "type": "string", "description": "YYYY-MM-DD: the day it counts from. Days before it don't break its streak." });
    props["archived"] = json!({ "type": "boolean", "description": "true pauses it: it leaves the lists and keeps its history. false brings it back." });
    json!({
        "type": "object",
        "properties": props,
        "required": ["habit"],
        "additionalProperties": false
    })
}

const WEEKDAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

fn date_arg(args: &Value) -> Result<Date, ToolError> {
    let today = habits::server_today();
    match args["date"].as_str().map(str::trim) {
        None | Some("") | Some("today") => Ok(today),
        Some("yesterday") => today
            .yesterday()
            .map_err(|_| ToolError("that date is out of range".into())),
        Some(s) => habits::parse_date(s).ok_or_else(|| {
            ToolError(format!(
                "date {s:?} should be YYYY-MM-DD, today or yesterday"
            ))
        }),
    }
}

/// A habit as an agent sees it: names, not ids.
fn short(c: &Connection, h: &Value) -> rusqlite::Result<Value> {
    let s = &h["stats"];
    let mut out = json!({
        "id": h["id"],
        "name": h["name"],
        "schedule": h["schedule"],
        "target": h["target"],
        "color": h["color"],
        "icon": h["icon"],
        "archived": h["archived"],
        "streak": { "current": s["current"], "best": s["best"], "unit": s["unit"] },
        "rate_30_days": s["rate"],
        "week_done": s["week_done"],
        "today": s["today"],
        "starts": h["starts"],
    });
    if h["notes"].as_str().is_some_and(|n| !n.is_empty()) {
        out["notes"] = h["notes"].clone();
    }
    if let Some(space) = h["space_id"].as_str() {
        out["space"] = c
            .query_row("SELECT name FROM spaces WHERE id = ?1", [space], |r| {
                r.get::<_, String>(0)
            })
            .optional()?
            .into();
    }
    if h["checkins"].is_array() {
        out["checkins"] = h["checkins"].clone();
    }
    Ok(out)
}

async fn names(ctx: &Ctx<'_>) -> Result<Names, ToolError> {
    let only = ctx.spaces.clone();
    Ok(ctx
        .engine
        .db
        .call(move |c| Ok(Names::load(c, only.as_deref())?))
        .await?)
}

/// Finds one habit the caller may see: by id, exact name, then start of
/// the name, ignoring case.
pub(super) fn find(
    c: &Connection,
    names: &Names,
    given: &str,
    today: Date,
) -> Result<Value, ToolError> {
    let all = habits::list(
        c,
        &Filter {
            only: names.only(),
            all: true,
            ..Filter::default()
        },
        today,
    )
    .map_err(anyhow::Error::from)?;
    let given = given.trim();
    let lower = given.to_lowercase();
    let name = |h: &&Value| h["name"].as_str().unwrap_or_default().to_lowercase();
    if let Some(h) = all.iter().find(|h| h["id"] == given) {
        return Ok(h.clone());
    }
    let exact: Vec<&Value> = all.iter().filter(|h| name(h) == lower).collect();
    let pick = if exact.is_empty() {
        all.iter().filter(|h| name(h).starts_with(&lower)).collect()
    } else {
        exact
    };
    match pick.as_slice() {
        [one] => Ok((*one).clone()),
        [] => Err(ToolError(format!(
            "no habit {given:?}; call list_habits for the names"
        ))),
        many => Err(ToolError(format!(
            "{given:?} could be {}; say which",
            many.iter()
                .map(|h| h["name"].as_str().unwrap_or_default())
                .collect::<Vec<_>>()
                .join(", ")
        ))),
    }
}

pub async fn list_habits(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let today = date_arg(&args)?;
    let names = names(ctx).await?;
    let filter = Filter {
        only: match args["space"].as_str() {
            Some(space) => Some(vec![names.space(space)?.id.clone()]),
            None => names.only(),
        },
        archived: Some(args["archived"].as_bool() == Some(true)),
        all: false,
    };
    let history = args["history"].as_i64().map(|n| n.clamp(1, 400));
    let habits = ctx
        .engine
        .db
        .call(move |c| {
            let mut out = Vec::new();
            for h in habits::list(c, &filter, today)? {
                let full = match (history, h["id"].as_str()) {
                    (Some(_), Some(id)) => habits::read(c, id, today, history)?,
                    _ => None,
                };
                out.push(short(c, full.as_ref().unwrap_or(&h))?);
            }
            Ok(out)
        })
        .await?;
    Ok(json!({
        "date": today.to_string(),
        "habits": habits,
    }))
}

/// `check_in` inside an open write: the habit's id and the day ticked.
pub fn check_in_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<(String, Date), ToolError> {
    let date = date_arg(args)?;
    let given = args["habit"]
        .as_str()
        .ok_or_else(|| ToolError("habit is required".into()))?;
    let habit = find(w.tx(), names, given, date)?;
    let id = habit["id"].as_str().unwrap_or_default().to_owned();
    let count_now = habits::read(w.tx(), &id, date, Some(1))?
        .and_then(|h| h["checkins"].get(0).and_then(|d| d["count"].as_i64()))
        .unwrap_or(0);
    let tick = match (args["action"].as_str(), args["count"].as_i64()) {
        (Some("done"), Some(n)) => Tick {
            count: Some(n),
            skipped: None,
        },
        (Some("done"), None) => Tick {
            count: Some((count_now + 1).min(999)),
            skipped: None,
        },
        (Some("skip"), _) => Tick {
            count: None,
            skipped: Some(true),
        },
        (Some("undo"), _) => Tick {
            count: Some(0),
            skipped: Some(false),
        },
        _ => return Err(ToolError("action must be done, skip or undo".into())),
    };
    habits::check_in(w, &id, date, tick)?;
    Ok((id, date))
}

/// A habit after a change, as tools answer.
pub fn habit_view(c: &Connection, id: &str, date: Date) -> Result<Value, ToolError> {
    let today = habits::server_today().max(date);
    let h = habits::read(c, id, today, None)?
        .ok_or_else(|| ToolError("that habit was just deleted".into()))?;
    Ok(json!({ "date": date.to_string(), "habit": short(c, &h)? }))
}

pub async fn check_in(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let (id, date) = in_write(ctx, move |w, names| check_in_in(w, names, &args)).await?;
    ctx.engine
        .db
        .call(move |c| Ok(habit_view(c, &id, date)))
        .await?
}

/// When the habit is due, from `days` or `per_week`; `None` if neither is
/// given.
fn schedule(args: &Value) -> Result<Option<Value>, ToolError> {
    match (args["days"].as_array(), args["per_week"].as_i64()) {
        (Some(_), Some(_)) => Err(ToolError("give days or per_week, not both".into())),
        (Some(days), None) => {
            let mut nums = Vec::new();
            for d in days {
                let d = d.as_str().unwrap_or_default().to_ascii_lowercase();
                let n = WEEKDAYS
                    .iter()
                    .position(|w| d.starts_with(w))
                    .ok_or_else(|| ToolError(format!("{d:?} isn't a weekday (mon ... sun)")))?;
                nums.push(n + 1);
            }
            nums.sort_unstable();
            nums.dedup();
            Ok(Some(match nums.len() {
                7 => json!({ "every": "day" }),
                _ => json!({ "days": nums }),
            }))
        }
        (None, Some(n)) => Ok(Some(json!({ "per_week": n }))),
        (None, None) => Ok(None),
    }
}

/// Refuses a name another habit the caller may see has, but for the habit
/// `but`.
fn name_is_free(
    c: &Connection,
    names: &Names,
    name: &str,
    but: Option<&str>,
) -> Result<(), ToolError> {
    let only = names.only().map(|o| json!(o).to_string());
    let taken: bool = c.query_row(
        "SELECT EXISTS (SELECT 1 FROM habits
         WHERE deleted = 0 AND lower(name) = ?1 AND id IS NOT ?2
           AND (?3 IS NULL OR space_id IN (SELECT value FROM json_each(?3))))",
        rusqlite::params![name.to_lowercase(), but, only],
        |r| r.get(0),
    )?;
    if taken {
        return Err(ToolError(format!("{name:?} already exists")));
    }
    Ok(())
}

/// The fields both create_habit and update_habit take as given.
fn other_fields(names: &Names, args: &Value) -> Result<Fields, ToolError> {
    let mut f = Fields::new();
    if let Some(t) = args.get("target").filter(|t| !t.is_null()) {
        f.insert("target".into(), t.clone());
    }
    if let Some(n) = args["notes"].as_str() {
        f.insert("notes".into(), json!(n));
    }
    for field in ["color", "icon"] {
        if let Some(v) = args[field].as_str() {
            f.insert(field.into(), json!(v.trim().to_lowercase()));
        }
    }
    if let Some(space) = args.get("space") {
        let id = super::spaces::link(names, space)?;
        if names.limited && id.is_null() {
            return Err(ToolError("keep the habit in a space of yours".into()));
        }
        f.insert("space_id".into(), id);
    }
    Ok(f)
}

/// `create_habit` inside an open write: the new habit's id.
pub fn create_habit_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<String, ToolError> {
    let name = args["name"].as_str().map(str::trim).unwrap_or_default();
    if name.is_empty() {
        return Err(ToolError("name can't be empty".into()));
    }
    let schedule = schedule(args)?.unwrap_or_else(|| json!({ "every": "day" }));
    name_is_free(w.tx(), names, name, None)?;
    let mut body = Fields::new();
    body.insert("name".into(), json!(name));
    body.insert("schedule".into(), schedule);
    if let Some(home) = names.home() {
        body.insert("space_id".into(), json!(home.id));
    }
    body.extend(other_fields(names, args)?);
    super::files::check_shown(w, names, body.get("notes"), &Value::Null)?;
    let defaults = [
        ("notes", json!("")),
        ("target", json!(1)),
        ("archived", json!(false)),
        ("position", json!("")),
        ("color", json!("")),
        ("icon", json!("")),
        ("starts", json!(crate::habits::server_today().to_string())),
        ("deleted", json!(false)),
    ];
    body.insert("id".into(), json!(w.new_id()));
    let (id, fields) = rest::prepare(body, &defaults, &["name"])?;
    rest::insert_in(w, Entity::Habit, &id, fields)?;
    Ok(id)
}

pub async fn create_habit(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let id = in_write(ctx, move |w, names| create_habit_in(w, names, &args)).await?;
    ctx.engine
        .db
        .call(move |c| Ok(new_habit_view(c, &id)))
        .await?
}

/// `update_habit` inside an open write: the habit's id.
pub fn update_habit_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<String, ToolError> {
    let given = args["habit"].as_str().unwrap_or_default();
    let habit = find(w.tx(), names, given, habits::server_today())?;
    let id = habit["id"].as_str().unwrap_or_default().to_owned();
    let mut f = other_fields(names, args)?;
    super::files::check_shown(w, names, f.get("notes"), &habit["notes"])?;
    match &args["name"] {
        Value::Null => {}
        Value::String(n) if !n.trim().is_empty() => {
            name_is_free(w.tx(), names, n.trim(), Some(&id))?;
            f.insert("name".into(), json!(n.trim()));
        }
        _ => return Err(ToolError("name can't be empty".into())),
    }
    if let Some(s) = schedule(args)? {
        f.insert("schedule".into(), s);
    }
    for field in ["starts", "archived"] {
        if let Some(v) = args.get(field).filter(|v| !v.is_null()) {
            f.insert(field.into(), v.clone());
        }
    }
    if f.is_empty() {
        return Err(ToolError("nothing to change".into()));
    }
    rest::update_in(w, Entity::Habit, &id, f)?;
    Ok(id)
}

/// `update_habit`.
pub async fn update_habit(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let id = in_write(ctx, move |w, names| update_habit_in(w, names, &args)).await?;
    ctx.engine
        .db
        .call(move |c| Ok(new_habit_view(c, &id)))
        .await?
}

/// A habit as `create_habit` answers: its streak as of today.
pub fn new_habit_view(c: &Connection, id: &str) -> Result<Value, ToolError> {
    let h = habits::read(c, id, habits::server_today(), None)?
        .ok_or_else(|| ToolError("the habit vanished".into()))?;
    Ok(short(c, &h)?)
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{items, seed, tool, tool_as, tool_error};
    use crate::testutil::TestApp;
    use serde_json::{Value, json};

    #[tokio::test]
    async fn habits_over_mcp() {
        let app = TestApp::new().await;
        seed(&app).await;
        let h = tool(
            &app,
            "create_habit",
            json!({"name": "Piano practice", "days": ["mon", "WED", "fri"]}),
        )
        .await;
        assert_eq!(h["schedule"], json!({"days": [1, 3, 5]}));
        assert_eq!(
            (h["color"].as_str(), h["icon"].as_str()),
            (Some(""), Some(""))
        );
        let water = tool(
            &app,
            "create_habit",
            json!({"name": "Water", "target": 8, "color": "Teal", "icon": "drop"}),
        )
        .await;
        assert_eq!(water["color"], "teal");
        assert_eq!(water["icon"], "drop");
        let msg = tool_error(&app, "create_habit", json!({"name": "water"})).await;
        assert!(msg.contains("already"), "{msg}");

        // The answer shows the habit as of today, so tick today: a fixed
        // date passed only on the day the test was written.
        let today = crate::habits::server_today().to_string();
        let r = tool(
            &app,
            "check_in",
            json!({"habit": "piano", "action": "done", "date": today}),
        )
        .await;
        assert_eq!(r["habit"]["today"]["done"], true, "{r}");
        assert_eq!(r["date"], today.as_str());
        // A past day is ticked too, and the answer still shows today.
        let r = tool(
            &app,
            "check_in",
            json!({"habit": "piano", "action": "done", "date": "2026-12-07"}),
        )
        .await;
        assert_eq!(r["date"], "2026-12-07");
        assert_eq!(r["habit"]["today"]["date"], today.as_str(), "{r}");

        // done adds one at a time toward the target.
        for _ in 0..3 {
            tool(
                &app,
                "check_in",
                json!({"habit": "Water", "action": "done", "date": "2026-12-07"}),
            )
            .await;
        }
        let r = tool(&app, "list_habits", json!({"date": "2026-12-07"})).await;
        let water = items(&r, "habits")
            .iter()
            .find(|h| h["name"] == "Water")
            .unwrap()
            .clone();
        assert_eq!(water["today"]["count"], 3);
        assert_eq!(water["today"]["done"], false);

        let r = tool(
            &app,
            "check_in",
            json!({"habit": "water", "action": "undo", "date": "2026-12-07"}),
        )
        .await;
        assert_eq!(r["habit"]["today"]["count"], 0);

        for (args, want) in [
            (json!({"habit": "guitar", "action": "done"}), "no habit"),
            (json!({"habit": "piano", "action": "jump"}), "action"),
            (
                json!({"habit": "piano", "action": "done", "date": "tmrw"}),
                "YYYY",
            ),
            (
                json!({"habit": "piano", "action": "done", "date": "9999-12-31"}),
                "YYYY",
            ),
        ] {
            let msg = tool_error(&app, "check_in", args).await;
            assert!(msg.contains(want), "{msg}");
        }
    }

    #[tokio::test]
    async fn a_habit_can_be_changed_and_deleted() {
        let app = TestApp::new().await;
        seed(&app).await;
        app.space("Music").await;
        for name in ["Piano", "Water"] {
            let new = json!({"name": name});
            tool(&app, "create_habit", new).await;
        }
        let h = tool(
            &app,
            "update_habit",
            json!({"habit": "pia", "name": "Piano practice", "days": ["mon", "fri"], "target": 2,
                   "notes": "Scales first", "icon": "music", "color": "pink", "space": "Music",
                   "starts": "2026-12-01"}),
        )
        .await;
        assert_eq!(h["name"], "Piano practice");
        assert_eq!(h["schedule"], json!({"days": [1, 5]}));
        assert_eq!(
            (&h["target"], &h["notes"]),
            (&json!(2), &json!("Scales first"))
        );
        assert_eq!(
            (&h["space"], &h["starts"]),
            (&json!("Music"), &json!("2026-12-01"))
        );
        let week = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
        let daily = json!({"habit": "piano", "days": week, "space": null});
        let h = tool(&app, "update_habit", daily).await;
        assert_eq!(h["schedule"], json!({"every": "day"}));
        assert!(h.get("space").is_none(), "{h}");
        for (args, want) in [
            (json!({"habit": "piano"}), "nothing to change"),
            (json!({"habit": "piano", "name": "water"}), "already exists"),
            (json!({"habit": "piano", "name": " "}), "can't be empty"),
            (json!({"habit": "piano", "starts": "monday"}), "starts"),
        ] {
            let msg = tool_error(&app, "update_habit", args).await;
            assert!(msg.contains(want), "{want}: {msg}");
        }

        // Its check-ins, only when asked.
        let done = json!({"habit": "piano", "action": "done", "date": "2026-12-07"});
        tool(&app, "check_in", done).await;
        let list = tool(&app, "list_habits", json!({"date": "2026-12-09"})).await;
        assert!(items(&list, "habits")[0].get("checkins").is_none());
        let back = json!({"date": "2026-12-09", "history": 7});
        let list = tool(&app, "list_habits", back).await;
        let days = &items(&list, "habits")[0]["checkins"];
        assert_eq!(
            days,
            &json!([{"date": "2026-12-07", "count": 1, "skipped": false}])
        );

        // Paused, then deleted, then back with its history.
        let pause = json!({"habit": "piano", "archived": true});
        assert_eq!(tool(&app, "update_habit", pause).await["archived"], true);
        let out = tool(&app, "delete_habit", json!({"habit": "piano"})).await;
        assert_eq!(out["deleted"], "Piano practice");
        let msg = tool_error(&app, "delete_habit", json!({"habit": "piano"})).await;
        assert!(msg.starts_with("no habit"), "{msg}");
        let restore = json!({"habit": "piano practice", "restore": true});
        let back = tool(&app, "delete_habit", restore.clone()).await;
        assert_eq!((&back["name"], &back["target"]), (&h["name"], &json!(2)));
        let msg = tool_error(&app, "delete_habit", restore).await;
        assert!(msg.starts_with("no deleted habit"), "{msg}");
    }

    #[tokio::test]
    async fn limited_agents_only_see_their_habits() {
        let mut app = TestApp::with_proxy().await;
        app.router = app.router.layer(axum::Extension(
            "n8n=Work;Claude=*"
                .parse::<crate::mcp::AgentSpaces>()
                .unwrap(),
        ));
        seed(&app).await;
        let text = |r: &Value| -> Value {
            serde_json::from_str(r["content"][0]["text"].as_str().unwrap())
                .unwrap_or_else(|_| r["content"][0]["text"].clone())
        };
        let r = tool_as(
            &app,
            "Claude",
            "create_habit",
            json!({"name": "Run", "space": "Personal"}),
        )
        .await;
        for (space, n) in [("Personal", 1), ("Work", 0)] {
            let args = json!({ "space": space });
            let r = tool_as(&app, "Claude", "list_habits", args).await;
            assert_eq!(text(&r)["habits"].as_array().unwrap().len(), n, "{r}");
        }
        assert_eq!(r["isError"], false, "{r}");
        let r = tool_as(&app, "n8n", "list_habits", json!({})).await;
        assert!(items(&text(&r), "habits").is_empty());
        let r = tool_as(
            &app,
            "n8n",
            "check_in",
            json!({"habit": "Run", "action": "done"}),
        )
        .await;
        assert_eq!(r["isError"], true);
        let args = json!({"name": "x", "space": "Personal"});
        let r = tool_as(&app, "n8n", "create_habit", args).await;
        assert_eq!(r["isError"], true);
        // One of its own goes in its space.
        let r = tool_as(&app, "n8n", "create_habit", json!({"name": "x"})).await;
        assert_eq!(text(&r)["space"], "Work", "{r}");
        let r = tool_as(&app, "n8n", "list_habits", json!({})).await;
        assert_eq!(items(&text(&r), "habits").len(), 1);
    }
}
