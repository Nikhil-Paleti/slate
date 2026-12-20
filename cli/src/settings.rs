//! `slate settings`: his settings for planning a day. Each is empty until
//! he sets it; slate has no defaults.

use clap::Args;
use serde_json::{Map, Value};

use crate::Ctx;
use crate::out::Done;

#[derive(Debug, Args)]
pub struct SettingsArgs {
    /// When his evening starts, 24-hour like 21:00, or none. From then on
    /// Today offers to move what's left to tomorrow.
    #[arg(long, value_name = "HH:MM")]
    evening: Option<String>,
}

fn show(v: &Value) -> String {
    format!(
        "evening starts  {}",
        v["evening_at"].as_str().unwrap_or("-")
    )
}

/// `slate settings [--evening 21:00|none]`: shows or sets them.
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
    let out = if body.is_empty() {
        ctx.api.get("/api/settings")?
    } else {
        ctx.api.patch("/api/settings", &Value::Object(body))?
    };
    ctx.out.show(&out, || show(&out));
    Ok(())
}
