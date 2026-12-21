//! `slate settings`: his settings for planning a day. Each is empty until
//! he sets it; slate has no defaults.

use clap::Args;
use serde_json::{Map, Value};

use crate::Ctx;
use crate::out::{Done, Fail};

#[derive(Debug, Args)]
pub struct SettingsArgs {
    /// When his evening starts, 24-hour like 21:00, or none. From then on
    /// Today offers to move what's left to tomorrow.
    #[arg(long, value_name = "HH:MM")]
    evening: Option<String>,
    /// The day his weeks start on, like monday or sun, or none. The calendar
    /// and the day strips start their weeks on it.
    #[arg(long, value_name = "DAY")]
    week_start: Option<String>,
}

fn show(v: &Value) -> String {
    let week = v["week_start"]
        .as_i64()
        .and_then(crate::dates::weekday_name)
        .unwrap_or_else(|| "-".into());
    format!(
        "evening starts  {}\nweek starts     {week}",
        v["evening_at"].as_str().unwrap_or("-")
    )
}

/// `slate settings [--evening 21:00|none] [--week-start monday|none]`: shows or sets them.
pub fn settings(ctx: &Ctx, a: SettingsArgs) -> Done {
    let mut body = Map::new();
    if let Some(e) = &a.evening {
        let v = if e.eq_ignore_ascii_case("none") {
            Value::Null
        } else {
            Value::String(e.clone())
        };
        body.insert("evening_at".into(), v);
    }
    if let Some(d) = &a.week_start {
        let v = if d.eq_ignore_ascii_case("none") {
            Value::Null
        } else {
            match crate::dates::weekday(d) {
                Some(n) => Value::from(n),
                None => {
                    return Err(Fail::new(format!(
                        "{d:?} isn't a day of the week; use monday, sun, …"
                    )));
                }
            }
        };
        body.insert("week_start".into(), v);
    }
    let out = if body.is_empty() {
        ctx.api.get("/api/settings")?
    } else {
        ctx.api.patch("/api/settings", &Value::Object(body))?
    };
    ctx.out.show(&out, || show(&out));
    Ok(())
}
