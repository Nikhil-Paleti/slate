//! `slate hours` and `slate week`: the hours he gives each space, and how
//! a week holds up against them. Every number is his setting; slate has
//! no default hours.

use clap::Args;
use serde_json::{Map, Value, json};

use crate::Ctx;
use crate::estimate::{length, show};
use crate::out::{Done, table};
use crate::resolve;

#[derive(Debug, Args)]
pub struct HoursArgs {
    /// The space to set, like WRK or Personal. Leave off to see them all.
    space: Option<String>,
    /// Hours for the space in a week: 40h, 14h, or none.
    #[arg(long, value_name = "LENGTH")]
    week: Option<String>,
    /// How long a working day is in the space, so estimates can use days:
    /// 8h, or none.
    #[arg(long, value_name = "LENGTH")]
    day: Option<String>,
}

fn len(v: &Value) -> String {
    v.as_i64().map(show).unwrap_or_else(|| "-".into())
}

/// `slate hours`: shows or sets each space's week and day.
pub fn hours(ctx: &Ctx, a: HoursArgs) -> Done {
    let mut body = Map::new();
    if let Some(w) = &a.week {
        body.insert("weekly_min".into(), length(w)?);
    }
    if let Some(d) = &a.day {
        let d = length(d)?;
        if d == 0 {
            return Err("a day takes at least a minute; use none to clear it".into());
        }
        body.insert("day_min".into(), d);
    }
    let spaces = resolve::spaces(ctx)?;
    let st = ctx.style;
    if body.is_empty() {
        let shown: Vec<&Value> = match &a.space {
            Some(s) => vec![resolve::pick_space(&spaces, s)?],
            None => spaces.iter().collect(),
        };
        ctx.out.show(&json!({ "spaces": shown }), || {
            let mut rows = vec![vec![
                String::new(),
                String::new(),
                st.dim("week"),
                st.dim("day"),
            ]];
            rows.extend(shown.iter().map(|s| {
                vec![
                    st.bold(s["key"].as_str().unwrap_or_default()),
                    s["name"].as_str().unwrap_or_default().into(),
                    len(&s["weekly_min"]),
                    len(&s["day_min"]),
                ]
            }));
            table(&rows)
        });
        return Ok(());
    }
    let Some(given) = &a.space else {
        return Err("say which space, like: slate hours WRK --week 40h".into());
    };
    let space = resolve::pick_space(&spaces, given)?;
    let id = space["id"].as_str().unwrap_or_default();
    let updated = ctx
        .api
        .patch(&format!("/api/spaces/{id}"), &Value::Object(body))?;
    ctx.out.show(&updated, || {
        format!(
            "{} ({}): {} a week, a day is {}",
            updated["name"].as_str().unwrap_or_default(),
            updated["key"].as_str().unwrap_or_default(),
            len(&updated["weekly_min"]),
            len(&updated["day_min"]),
        )
    });
    Ok(())
}

#[derive(Debug, Args)]
pub struct WeekArgs {
    /// Space key or name, or `all`. Default: the one from `slate use`, else all.
    #[arg(short, long)]
    space: Option<String>,
}

/// `slate week`: each space's hours against what's planned and tracked.
pub fn week(ctx: &Ctx, a: WeekArgs) -> Done {
    let spaces = match resolve::space(ctx, a.space.as_deref())? {
        Some(s) => vec![s],
        None => resolve::spaces(ctx)?,
    };
    let mut weeks = Vec::new();
    for s in &spaces {
        let id = s["id"].as_str().unwrap_or_default();
        // The week holding this computer's today, the same day `--on today` plans
        // for. Left to the server, the week would turn at its 4 AM day end instead.
        let today = crate::dates::today();
        let mut w = ctx
            .api
            .get(&format!("/api/spaces/{id}/week?today={today}"))?;
        w["key"] = s["key"].clone();
        w["name"] = s["name"].clone();
        weeks.push(w);
    }
    let st = ctx.style;
    ctx.out.show(&json!({ "spaces": weeks }), || {
        let mut out = Vec::new();
        for w in &weeks {
            let key = w["key"].as_str().unwrap_or_default();
            let head = match w["week_minutes"].as_i64() {
                Some(m) => format!("{} a week", show(m)),
                None => st.dim(&format!("no hours set (slate hours {key} --week 40h)")),
            };
            out.push(format!(
                "{}  {}  {head}",
                st.bold(key),
                w["name"].as_str().unwrap_or_default()
            ));
            out.push(format!(
                "     planned {}  (tasks {}, habits {}, interests {})",
                len(&w["planned_minutes"]),
                len(&w["tasks_minutes"]),
                len(&w["habits_minutes"]),
                len(&w["interests_minutes"]),
            ));
            let mut line = format!("     tracked {}", len(&w["tracked_minutes"]));
            match (w["left_minutes"].as_i64(), w["over_minutes"].as_i64()) {
                (_, Some(over)) if over > 0 => {
                    line.push_str(&format!(
                        "   {}",
                        st.red(&format!("over by {}", show(over)))
                    ));
                }
                (Some(left), _) => line.push_str(&format!("   left {}", show(left))),
                _ => {}
            }
            if let Some(f) = w["factor"].as_f64()
                && f != 1.0
            {
                line.push_str(&st.dim(&format!("   estimates ×{f}")));
            }
            out.push(line);
            let unestimated = w["unestimated_tasks"].as_i64().unwrap_or(0);
            if unestimated > 0 {
                out.push(st.yellow(&format!(
                    "     {unestimated} planned task{} with no estimate",
                    if unestimated == 1 { "" } else { "s" }
                )));
            }
        }
        out.join("\n") + "\n"
    });
    Ok(())
}
