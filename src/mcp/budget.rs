//! `set_budget`: Nikhil's time budgets. Each is his setting, never a
//! default: a space's hours a week and its day length, a habit's minutes a
//! session, and an interest's minutes a week per space.

use serde_json::{Value, json};

use super::habits;
use super::interests::{interest_view, refuse_limited_names};
use super::names::Names;
use super::tools::{Ctx, ToolError, ToolResult};
use super::write::in_write;
use crate::engine::LocalWriter;
use crate::model::Entity;
use crate::rest::{self, Fields};

const LENGTH: &str = "A length like 40h, 8h, 1h30 or 45m, or minutes as a number; null clears it.";

pub fn set_budget_schema() -> Value {
    let length = json!({ "type": ["string", "integer", "null"], "description": LENGTH });
    json!({
        "type": "object",
        "properties": {
            "space": { "type": "string", "description": "Space key or name, to set its week and day." },
            "week": length,
            "day": { "type": ["string", "integer", "null"], "description": "How long his working day is in the space, so an estimate of 2d means something. A length like 8h; null clears it." },
            "habit": { "type": "string", "description": "A habit's name or id, to set minutes." },
            "minutes": { "type": ["string", "integer", "null"], "description": "How long one session of the habit takes, like 30m or 1h; null clears it." },
            "interest": { "type": "string", "description": "An interest's name or id, to set per_week." },
            "per_week": {
                "type": ["object", "null"],
                "additionalProperties": { "type": ["string", "integer", "null"] },
                "description": "Time a week for the interest by space key, like {\"WRK\": \"4h\", \"PER\": \"2h\"}. A null space removes it; null for the whole thing clears every space."
            }
        },
        "additionalProperties": false
    })
}

/// A length in minutes; 0 is allowed, since a week can have no hours.
fn length(v: &Value, what: &str) -> Result<Value, ToolError> {
    let zero = match v {
        Value::Null => return Ok(Value::Null),
        Value::Number(n) => n.as_i64() == Some(0),
        Value::String(s) => {
            let s = s.trim().trim_end_matches(['h', 'm']);
            !s.is_empty() && s.chars().all(|c| c == '0')
        }
        _ => false,
    };
    if zero {
        return Ok(json!(0));
    }
    crate::duration::from_json(v, None)
        .map(Value::from)
        .map_err(|e| ToolError(format!("{what}: {e}")))
}

enum Changed {
    Space(String),
    Habit(String),
    Interest(String),
}

fn set_in(w: &mut LocalWriter<'_>, names: &Names, args: &Value) -> Result<Changed, ToolError> {
    let has = |k: &str| args.get(k).is_some();
    let targets = ["space", "habit", "interest"]
        .iter()
        .filter(|k| has(k))
        .count();
    if targets != 1 {
        return Err(ToolError(
            "give one of space (with week or day), habit (with minutes) or interest (with per_week)"
                .into(),
        ));
    }
    if let Some(given) = args["space"].as_str() {
        let space = names.space(given)?;
        let mut f = Fields::new();
        if has("week") {
            f.insert("weekly_min".into(), length(&args["week"], "week")?);
        }
        if has("day") {
            f.insert("day_min".into(), length(&args["day"], "day")?);
        }
        if f.is_empty() {
            return Err(ToolError("give week, day or both".into()));
        }
        let id = space.id.clone();
        rest::update_in(w, Entity::Space, &id, f)?;
        return Ok(Changed::Space(id));
    }
    if let Some(given) = args["habit"].as_str() {
        if !has("minutes") {
            return Err(ToolError("give minutes for the habit".into()));
        }
        let habit = habits::find(w.tx(), names, given, crate::habits::server_today())?;
        let id = habit["id"].as_str().unwrap_or_default().to_owned();
        let mut f = Fields::new();
        f.insert("minutes".into(), length(&args["minutes"], "minutes")?);
        rest::update_in(w, Entity::Habit, &id, f)?;
        return Ok(Changed::Habit(id));
    }
    refuse_limited_names(names)?;
    let given = args["interest"].as_str().unwrap_or_default();
    let id = crate::interests::resolve(w.tx(), given.trim())?
        .ok_or_else(|| ToolError(format!("no interest {given:?}; see list_interests")))?;
    let budget = match &args["per_week"] {
        Value::Null if has("per_week") => Value::Null,
        Value::Object(by_key) => {
            let now = crate::interests::read(w.tx(), &id)?
                .map(|i| i["budget"].clone())
                .unwrap_or(Value::Null);
            let mut out = now.as_object().cloned().unwrap_or_default();
            for (key, v) in by_key {
                let space = names.space(key)?;
                match length(v, key)? {
                    Value::Null => out.remove(&space.id),
                    m => out.insert(space.id.clone(), m),
                };
            }
            Value::Object(out)
        }
        _ => return Err(ToolError("give per_week, like {\"WRK\": \"4h\"}".into())),
    };
    let mut f = Fields::new();
    f.insert("budget".into(), budget);
    rest::update_in(w, Entity::Interest, &id, f)?;
    Ok(Changed::Interest(id))
}

/// `set_budget`.
pub async fn set_budget(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let changed = in_write(ctx, move |w, names| set_in(w, names, &args)).await?;
    ctx.engine
        .db
        .call(move |c| {
            Ok(match changed {
                Changed::Space(id) => c
                    .query_row(
                        "SELECT key, name, weekly_min, day_min FROM spaces WHERE id = ?1",
                        [&id],
                        |r| {
                            Ok(json!({ "space": {
                                "key": r.get::<_, String>(0)?,
                                "name": r.get::<_, String>(1)?,
                                "week_minutes": r.get::<_, Option<i64>>(2)?,
                                "day_minutes": r.get::<_, Option<i64>>(3)?,
                            }}))
                        },
                    )
                    .map_err(|e| ToolError(e.to_string())),
                Changed::Habit(id) => habits::habit_view(c, &id, crate::habits::server_today()),
                Changed::Interest(id) => interest_view(c, &id).map(|i| json!({ "interest": i })),
            })
        })
        .await?
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{ME, seed, tool, tool_error};
    use crate::testutil::TestApp;
    use axum::http::Method;
    use serde_json::json;

    #[tokio::test]
    async fn budgets_are_his_settings() {
        let app = TestApp::new().await;
        seed(&app).await;

        let ctx = tool(&app, "get_context", json!({})).await;
        assert!(
            ctx["spaces"][0]["week_minutes"].is_null(),
            "nothing set yet"
        );

        let out = tool(
            &app,
            "set_budget",
            json!({"space": "WRK", "week": "40h", "day": "8h"}),
        )
        .await;
        assert_eq!(out["space"]["week_minutes"], 2400);
        assert_eq!(out["space"]["day_minutes"], 480);
        let out = tool(&app, "set_budget", json!({"space": "PER", "week": 0})).await;
        assert_eq!(out["space"]["week_minutes"], 0);
        let out = tool(&app, "set_budget", json!({"space": "WRK", "day": null})).await;
        assert!(out["space"]["day_minutes"].is_null());
        assert_eq!(out["space"]["week_minutes"], 2400, "untouched");
        let ctx = tool(&app, "get_context", json!({})).await;
        assert_eq!(ctx["spaces"][0]["week_minutes"], 2400);
        let week = &ctx["spaces"][0]["this_week"];
        assert_eq!(week["week_minutes"], 2400);
        assert_eq!(week["left_minutes"], 2400, "{week}");
        assert_eq!(week["over_minutes"], 0);

        app.request_with(
            Method::POST,
            "/api/habits",
            Some(json!({"id": "h", "space_id": "w", "name": "Build a kernel"})),
            &ME,
        )
        .await;
        let out = tool(
            &app,
            "set_budget",
            json!({"habit": "build", "minutes": "1h30"}),
        )
        .await;
        assert_eq!(out["habit"]["minutes"], 90);

        tool(&app, "create_interest", json!({"name": "Kernels"})).await;
        let out = tool(
            &app,
            "set_budget",
            json!({"interest": "kernels", "per_week": {"WRK": "4h", "PER": "1h"}}),
        )
        .await;
        assert_eq!(out["interest"]["budget"], json!({"WRK": 240, "PER": 60}));
        let out = tool(
            &app,
            "set_budget",
            json!({"interest": "kernels", "per_week": {"PER": null}}),
        )
        .await;
        assert_eq!(out["interest"]["budget"], json!({"WRK": 240}));
        let out = tool(
            &app,
            "set_budget",
            json!({"interest": "kernels", "per_week": null}),
        )
        .await;
        assert_eq!(out["interest"]["budget"], json!({}));

        let e = tool_error(
            &app,
            "set_budget",
            json!({"space": "WRK", "habit": "build"}),
        )
        .await;
        assert!(e.contains("give one of"), "{e}");
        let e = tool_error(&app, "set_budget", json!({"space": "WRK", "week": "soon"})).await;
        assert!(e.starts_with("week:"), "{e}");
        let e = tool_error(&app, "set_budget", json!({"space": "WRK", "week": "200h"})).await;
        assert!(!e.is_empty());
    }
}
