//! Tools for habits: see how they're going, tick a day, add one.

use jiff::civil::Date;
use rusqlite::Connection;
use serde_json::{Value, json};

use super::names::Names;
use super::tools::{Ctx, ToolError, ToolResult};
use super::write::in_write;
use crate::engine::LocalWriter;
use crate::habits::{self, Filter, Tick};
use crate::model::Entity;
use crate::rest::{self, Fields};

const DATE: &str = "YYYY-MM-DD, today or yesterday. Default today (the owner's day, which \
ends at 4 AM).";

pub fn list_habits_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "space": { "type": "string", "description": "Space key or name. Leave out for every space." },
            "date": { "type": "string", "description": DATE },
            "archived": { "type": "boolean", "description": "List paused habits instead. Default false." }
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

pub fn create_habit_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "space": { "type": "string", "description": "Space key or name." },
            "name": { "type": "string" },
            "days": {
                "type": "array",
                "items": { "type": "string", "enum": ["mon", "tue", "wed", "thu", "fri", "sat", "sun"] },
                "description": "Only these weekdays. Leave out (and per_week) for every day."
            },
            "per_week": { "type": "integer", "minimum": 1, "maximum": 7, "description": "Any this many days a week, instead of set days." },
            "target": { "type": "integer", "minimum": 1, "maximum": 99, "description": "Times a day that count as done. Default 1." },
            "notes": { "type": "string", "description": "Markdown." },
            "color": {
                "type": "string",
                "enum": ["blue", "orange", "teal", "amber", "purple", "pink", "green", "red", "gray"],
                "description": "A color to keep with the habit. The app shows every habit in its theme."
            },
            "icon": {
                "type": "string",
                "description": "An icon name from the app's set, like book, dumbbell, drop, pen, music or moon. \
                Leave out for a plain dot."
            },
            "area": super::interests::link_schema("habit")
        },
        "required": ["space", "name"],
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
fn short(h: &Value) -> Value {
    let s = &h["stats"];
    json!({
        "id": h["id"],
        "name": h["name"],
        "space": h["space_key"],
        "schedule": h["schedule"],
        "target": h["target"],
        "minutes": h["minutes"],
        "color": h["color"],
        "icon": h["icon"],
        "archived": h["archived"],
        "streak": { "current": s["current"], "best": s["best"], "unit": s["unit"] },
        "rate_30_days": s["rate"],
        "week_done": s["week_done"],
        "today": s["today"],
    })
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
            spaces: names.space_ids(),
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
    let space = match args["space"].as_str() {
        Some(s) => Some(names.space(s)?.id.clone()),
        None => None,
    };
    let filter = Filter {
        space: space.clone(),
        spaces: names.space_ids(),
        archived: Some(args["archived"].as_bool() == Some(true)),
        all: false,
    };
    let list = ctx
        .engine
        .db
        .call(move |c| Ok(habits::list(c, &filter, today)?))
        .await?;
    let habits = list.iter().map(short).collect();
    Ok(json!({
        "date": today.to_string(),
        "spaces": names.by_space(habits, "habits", space.as_deref()),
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
    Ok(json!({ "date": date.to_string(), "habit": short(&h) }))
}

pub async fn check_in(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let (id, date) = in_write(ctx, move |w, names| check_in_in(w, names, &args)).await?;
    ctx.engine
        .db
        .call(move |c| Ok(habit_view(c, &id, date)))
        .await?
}

/// `create_habit` inside an open write: the new habit's id.
pub fn create_habit_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<String, ToolError> {
    let space = names.space(args["space"].as_str().unwrap_or_default())?;
    let name = args["name"].as_str().map(str::trim).unwrap_or_default();
    if name.is_empty() {
        return Err(ToolError("name can't be empty".into()));
    }
    let schedule = match (args["days"].as_array(), args["per_week"].as_i64()) {
        (Some(_), Some(_)) => {
            return Err(ToolError("give days or per_week, not both".into()));
        }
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
            json!({ "days": nums })
        }
        (None, Some(n)) => json!({ "per_week": n }),
        (None, None) => json!({ "every": "day" }),
    };
    let taken = w.tx().query_row(
        "SELECT EXISTS (SELECT 1 FROM habits
         WHERE deleted = 0 AND space_id = ?1 AND lower(name) = ?2)",
        rusqlite::params![space.id, name.to_lowercase()],
        |r| r.get::<_, bool>(0),
    )?;
    if taken {
        return Err(ToolError(format!("{name:?} already exists in that space")));
    }
    let mut body = Fields::new();
    body.insert("space_id".into(), json!(space.id));
    body.insert("name".into(), json!(name));
    body.insert("schedule".into(), schedule);
    if let Some(t) = args.get("target").filter(|t| !t.is_null()) {
        body.insert("target".into(), t.clone());
    }
    if let Some(n) = args["notes"].as_str() {
        body.insert("notes".into(), json!(n));
    }
    for field in ["color", "icon"] {
        if let Some(v) = args[field].as_str() {
            body.insert(field.into(), json!(v.trim().to_lowercase()));
        }
    }
    if let Some(interest) = args.get("area") {
        let id = super::interests::link(w.tx(), names.limited, interest)?;
        body.insert("interest_id".into(), id);
    }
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
    let (id, fields) = rest::prepare(body, &defaults, &["space_id", "name"])?;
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

/// A habit as `create_habit` answers: its streak as of today.
pub fn new_habit_view(c: &Connection, id: &str) -> Result<Value, ToolError> {
    let h = habits::read(c, id, habits::server_today(), None)?
        .ok_or_else(|| ToolError("the habit vanished".into()))?;
    Ok(short(&h))
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{flat, seed, tool, tool_as, tool_error};
    use crate::testutil::TestApp;
    use serde_json::{Value, json};

    #[tokio::test]
    async fn habits_over_mcp() {
        let app = TestApp::new().await;
        seed(&app).await;
        let h = tool(
            &app,
            "create_habit",
            json!({"space": "PER", "name": "Piano practice", "days": ["mon", "WED", "fri"]}),
        )
        .await;
        assert_eq!(h["schedule"], json!({"days": [1, 3, 5]}));
        assert_eq!(h["space"], "PER");
        assert_eq!(
            (h["color"].as_str(), h["icon"].as_str()),
            (Some(""), Some(""))
        );
        let water = tool(
            &app,
            "create_habit",
            json!({"space": "PER", "name": "Water", "target": 8, "color": "Teal", "icon": "drop"}),
        )
        .await;
        assert_eq!(water["color"], "teal");
        assert_eq!(water["icon"], "drop");
        let msg = tool_error(
            &app,
            "create_habit",
            json!({"space": "PER", "name": "water"}),
        )
        .await;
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
        let water = flat(&r, "habits")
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
    async fn limited_agents_only_see_their_habits() {
        let mut app = TestApp::with_proxy().await;
        app.router = app.router.layer(axum::Extension(
            "n8n=WRK;Claude=*"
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
            json!({"space": "PER", "name": "Run"}),
        )
        .await;
        assert_eq!(r["isError"], false, "{r}");
        let r = tool_as(&app, "n8n", "list_habits", json!({})).await;
        assert!(flat(&text(&r), "habits").is_empty());
        let r = tool_as(
            &app,
            "n8n",
            "check_in",
            json!({"habit": "Run", "action": "done"}),
        )
        .await;
        assert_eq!(r["isError"], true);
        let r = tool_as(
            &app,
            "n8n",
            "create_habit",
            json!({"space": "PER", "name": "x"}),
        )
        .await;
        assert_eq!(r["isError"], true);
    }
}
