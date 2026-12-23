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
    /// Archive done or canceled work once it has been closed this long:
    /// 90d, 12w, 6m, 1y, or none to stop. One setting for every space.
    #[arg(long, value_name = "LENGTH")]
    archive_after: Option<String>,
    /// How a task or note opens in the app: page for the whole page, side
    /// for the bar beside the list, or none for the app's own choice.
    #[arg(long, value_name = "HOW", ignore_case = true, value_parser = ["page", "side", "none"])]
    open_in: Option<String>,
    /// The view topics open in: list, board or canvas, or none for the
    /// app's own choice. One you switch in the app keeps its own.
    #[arg(long, value_name = "VIEW", ignore_case = true, value_parser = ["list", "board", "canvas", "none"])]
    topic_view: Option<String>,
    /// The view spaces open in: tasks or canvas, or none for the app's own
    /// choice.
    #[arg(long, alias = "area-view", value_name = "VIEW", ignore_case = true, value_parser = ["tasks", "canvas", "none"])]
    space_view: Option<String>,
    /// Whether a task's subtasks show in the app without opening it first:
    /// on, or off to start them folded.
    #[arg(long, value_name = "ON", ignore_case = true, value_parser = ["on", "off"])]
    expand_subtasks: Option<String>,
    /// The largest picture slate takes, in MB, or none for no limit.
    #[arg(long, value_name = "MB")]
    file_max_mb: Option<String>,
    /// Remove a picture no text shows any more after this long: 30d, 6m,
    /// or none to keep them all.
    #[arg(long, value_name = "LENGTH")]
    remove_files_after: Option<String>,
    /// The app's color on every device, or none for the app's own, blue.
    #[arg(long, value_name = "COLOR", ignore_case = true, value_parser = ["blue", "violet", "magenta", "red", "orange", "yellow", "green", "cyan", "none"])]
    theme: Option<String>,
}

/// Days in `90d`, `12w`, `6m` or `1y`; a month counts 30 days, a year 365.
fn days(len: &str) -> Option<i64> {
    let len = len.trim().to_ascii_lowercase();
    let at = len.find(|c: char| !c.is_ascii_digit())?;
    let n: i64 = len[..at].parse().ok().filter(|n| *n > 0)?;
    let per = match len[at..].trim() {
        "d" | "day" | "days" => 1,
        "w" | "week" | "weeks" => 7,
        "m" | "month" | "months" => 30,
        "y" | "year" | "years" => 365,
        _ => return None,
    };
    n.checked_mul(per)
}

fn show(v: &Value) -> String {
    let week = v["week_start"]
        .as_i64()
        .and_then(crate::dates::weekday_name)
        .unwrap_or_else(|| "-".into());
    let archive = v["archive_after_days"]
        .as_i64()
        .map(|d| format!("{d} days after closing"))
        .unwrap_or_else(|| "-".into());
    let opens = match v["open_in"].as_str() {
        Some("page") => "full page",
        Some("side") => "side bar",
        _ => "-",
    };
    format!(
        "evening starts  {}\nweek starts     {week}\narchive         {archive}\ntasks open in   {opens}\n\
         topics open in  {}\nspaces open in  {}\nsubtasks        {}\n\
         largest picture {}\nunused pictures {}\ntheme           {}",
        v["evening_at"].as_str().unwrap_or("-"),
        v["topic_view"].as_str().unwrap_or("-"),
        v["space_view"].as_str().unwrap_or("-"),
        if v["expand_subtasks"] == true {
            "expanded"
        } else {
            "folded"
        },
        v["file_max_mb"]
            .as_i64()
            .map_or("-".into(), |n| format!("{n} MB")),
        v["remove_files_after_days"]
            .as_i64()
            .map_or("-".into(), |d| format!("removed after {d} days")),
        v["theme_color"].as_str().unwrap_or("-"),
    )
}

/// `slate settings [--evening 21:00|none] [--week-start monday|none]
/// [--archive-after 90d|none] [--open-in page|side|none]
/// [--topic-view list|board|canvas|none] [--space-view tasks|canvas|none]
/// [--expand-subtasks on|off] [--file-max-mb 20|none]
/// [--remove-files-after 30d|none] [--theme green|none]`:
/// shows or sets them.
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
    for (field, given) in [
        ("archive_after_days", &a.archive_after),
        ("remove_files_after_days", &a.remove_files_after),
    ] {
        let Some(len) = given else { continue };
        let v = if len.eq_ignore_ascii_case("none") {
            Value::Null
        } else {
            match days(len) {
                Some(n) => Value::from(n),
                None => {
                    return Err(Fail::new(format!(
                        "can't read {len:?}; try 90d, 12w, 6m, 1y or none"
                    )));
                }
            }
        };
        body.insert(field.into(), v);
    }
    if let Some(mb) = &a.file_max_mb {
        let v = match mb.trim().parse::<u32>() {
            Ok(n) if n > 0 => Value::from(n),
            _ if mb.eq_ignore_ascii_case("none") => Value::Null,
            _ => {
                return Err(Fail::new(format!(
                    "can't read {mb:?}; give a number of MB, like 20, or none"
                )));
            }
        };
        body.insert("file_max_mb".into(), v);
    }
    if let Some(on) = &a.expand_subtasks {
        body.insert(
            "expand_subtasks".into(),
            on.eq_ignore_ascii_case("on").into(),
        );
    }
    for (field, given) in [
        ("open_in", &a.open_in),
        ("topic_view", &a.topic_view),
        ("space_view", &a.space_view),
        ("theme_color", &a.theme),
    ] {
        let Some(how) = given else { continue };
        let v = match how.to_ascii_lowercase() {
            h if h == "none" => Value::Null,
            h => Value::String(h),
        };
        body.insert(field.into(), v);
    }
    let out = if body.is_empty() {
        ctx.api.get("/api/v2/settings")?
    } else {
        ctx.api.patch("/api/v2/settings", &Value::Object(body))?
    };
    ctx.out.show(&out, || show(&out));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::days;

    #[test]
    fn reads_lengths_in_days() {
        assert_eq!(days("90d"), Some(90));
        assert_eq!(days("12w"), Some(84));
        assert_eq!(days("6m"), Some(180));
        assert_eq!(days("1y"), Some(365));
        assert_eq!(days("2 weeks"), Some(14));
        assert_eq!(days("0d"), None);
        assert_eq!(days("soon"), None);
        assert_eq!(days("90"), None);
    }
}
