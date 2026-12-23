//! `slate habits` and `slate habit add|done|skip|undo|log|archive`.
//!
//! The server works out streaks; the CLI only says which day it is here
//! (`?today=`), with the day running until 4 AM like everywhere else.

use clap::{Args, Subcommand};
use jiff::civil::Date;
use serde_json::{Value, json};

use crate::out::{Done, Fail, Style, table};
use crate::resolve::{self, enc, squash};
use crate::{Ctx, dates, order};

const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

#[derive(Debug, Args)]
pub struct ListArgs {
    /// Space key or name, or `all`. Default: the one from `slate use`, else all.
    #[arg(short, long)]
    space: Option<String>,

    /// Show archived habits too.
    #[arg(short, long)]
    all: bool,

    /// Show how this day stands instead of today: yesterday, fri, dec 3.
    #[arg(long)]
    date: Option<String>,
}

#[derive(Debug, Args)]
pub struct Which {
    /// Its name, or the start of it.
    habit: String,
    /// Look in this space only.
    #[arg(short, long)]
    space: Option<String>,
}

#[derive(Debug, Args)]
pub struct Day {
    #[command(flatten)]
    which: Which,
    /// The day: yesterday, fri, dec 3. Default: today (until 4 AM).
    #[arg(long)]
    date: Option<String>,
}

/// The colors a habit or a topic can have: mica's label hues, or none.
pub const HUES: [&str; 10] = [
    "blue", "orange", "teal", "amber", "purple", "pink", "green", "red", "gray", "none",
];

/// One of [`HUES`] as slate keeps it.
pub fn hue(name: &str) -> &str {
    if name == "none" { "" } else { name }
}

#[derive(Debug, Args)]
pub struct AddArgs {
    /// Its name.
    name: String,
    /// Space key or name. Default: the one from `slate use`.
    #[arg(short, long)]
    space: Option<String>,
    /// Only on these weekdays: mon,wed,fri. Default: every day.
    #[arg(long, value_delimiter = ',', conflicts_with = "per_week")]
    days: Vec<String>,
    /// Any N days a week instead of set days.
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=7))]
    per_week: Option<u8>,
    /// Times a day that count as done, like 8 for glasses of water.
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=99))]
    target: Option<u8>,
    /// Notes, in markdown.
    #[arg(short, long)]
    notes: Option<String>,
    /// A color to keep with it. The app shows every habit in its theme.
    #[arg(long, value_parser = HUES)]
    color: Option<String>,
    /// Its icon in the app, like book, dumbbell, drop, pen or music.
    #[arg(long)]
    icon: Option<String>,

    /// An area it's for (see slate areas).
    #[arg(short, long, alias = "interest", short_alias = 'i')]
    area: Option<String>,
}

#[derive(Debug, Args)]
pub struct EditArgs {
    #[command(flatten)]
    which: Which,
    /// New name.
    #[arg(long)]
    name: Option<String>,
    /// Only on these weekdays: mon,wed,fri. All seven is every day.
    #[arg(long, value_delimiter = ',', conflicts_with = "per_week")]
    days: Vec<String>,
    /// Any N days a week instead of set days; 7 is every day.
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=7))]
    per_week: Option<u8>,
    /// Times a day that count as done.
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=99))]
    target: Option<u8>,
    /// New notes, in markdown.
    #[arg(short, long)]
    notes: Option<String>,
    /// The day it counts from: today, dec 3. Days before it don't break
    /// its streak.
    #[arg(long, value_name = "DAY")]
    starts: Option<String>,
    /// A color to keep with it, or none.
    #[arg(long, value_parser = HUES)]
    color: Option<String>,
    /// Its icon in the app, like book or drop, or none.
    #[arg(long)]
    icon: Option<String>,
    /// The area it's for, or none.
    #[arg(short, long)]
    area: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Make a habit: slate habit add Run --days mon,wed,fri --color orange
    Add(AddArgs),
    /// Change a habit: slate habit edit run --days mon,wed,fri
    Edit(EditArgs),
    /// Delete a habit with its check-ins; restore brings it back.
    #[command(visible_alias = "delete")]
    Rm(Which),
    /// Bring a deleted habit back, with its check-ins.
    Restore {
        /// Its whole name.
        habit: String,
    },
    /// Tick a habit for today (or --date). Counted habits go up by one.
    Done {
        #[command(flatten)]
        day: Day,
        /// Set the day's count to this instead of adding one.
        #[arg(long, value_parser = clap::value_parser!(u16).range(0..=999))]
        count: Option<u16>,
    },
    /// Take a day off: it doesn't break the streak.
    Skip(Day),
    /// Clear a day's tick or skip.
    Undo(Day),
    /// Show the last weeks as a grid, with streaks.
    Log {
        #[command(flatten)]
        which: Which,
        /// How many weeks.
        #[arg(short, long, default_value_t = 12, value_parser = clap::value_parser!(u16).range(1..=53))]
        weeks: u16,
    },
    /// How long one session takes: slate habit minutes kernel 1h30
    Minutes {
        #[command(flatten)]
        which: Which,
        /// 30m, 1h, 1h30, or none to clear it.
        length: String,
    },
    /// Put a habit away; its history stays.
    Archive(Which),
    /// Bring an archived habit back.
    Unarchive(Which),
}

fn today_or(text: Option<&str>) -> Result<Date, Fail> {
    let today = dates::habit_today();
    match text {
        None => Ok(today),
        Some(t) => Ok(dates::past(t, today)?),
    }
}

/// Habits in `space` (or every space), archived ones included when asked,
/// with streaks as of `today`.
fn habits(ctx: &Ctx, space: Option<&str>, archived: bool, today: Date) -> Result<Vec<Value>, Fail> {
    let mut path = format!("/api/habits?today={today}");
    if archived {
        path.push_str("&archived=all");
    }
    if let Some(id) = space {
        path.push_str(&format!("&space={}", enc(id)));
    }
    Ok(ctx.api.get(&path)?["habits"]
        .as_array()
        .cloned()
        .unwrap_or_default())
}

/// The habit `name` means: exact name first, then the start of one.
fn pick<'a>(habits: &'a [Value], name: &str) -> Result<&'a Value, Fail> {
    let want = squash(name);
    let named = |h: &&Value| h["name"].as_str().map(squash).unwrap_or_default();
    let exact: Vec<&Value> = habits.iter().filter(|h| named(h) == want).collect();
    let found = if exact.is_empty() && !want.is_empty() {
        habits
            .iter()
            .filter(|h| named(h).starts_with(&want))
            .collect()
    } else {
        exact
    };
    match found.as_slice() {
        [one] => Ok(one),
        [] => Err(Fail::new(format!("no habit {name:?}"))),
        many => Err(Fail::new(format!(
            "{name:?} could be {}; say more, or pass --space",
            many.iter()
                .filter_map(|h| h["name"].as_str())
                .collect::<Vec<_>>()
                .join(" or ")
        ))),
    }
}

fn find(ctx: &Ctx, w: &Which, today: Date) -> Result<Value, Fail> {
    let space = resolve::space(ctx, w.space.as_deref())?;
    let list = habits(
        ctx,
        space.as_ref().and_then(|s| s["id"].as_str()),
        true,
        today,
    )?;
    Ok(pick(&list, &w.habit)?.clone())
}

/// `every day`, `mon wed fri`, `3× a week`, with `, 8× a day` for targets.
fn schedule_text(h: &Value) -> String {
    let s = &h["schedule"];
    let mut text = if let Some(n) = s["per_week"].as_i64() {
        format!("{n}× a week")
    } else if let Some(days) = s["days"].as_array() {
        days.iter()
            .filter_map(|d| d.as_u64())
            .filter_map(|d| DAYS.get(d as usize - 1))
            .copied()
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        "every day".into()
    };
    let target = h["target"].as_i64().unwrap_or(1);
    if target > 1 {
        text.push_str(&format!(", {target}× a day"));
    }
    text
}

fn streak_text(st: Style, stats: &Value) -> String {
    let n = stats["current"].as_i64().unwrap_or(0);
    let unit = stats["unit"].as_str().unwrap_or("day");
    match n {
        0 => st.dim("no streak"),
        1 => format!("1 {unit}"),
        n => format!("{n} {unit}s"),
    }
}

/// ✓ done, – skipped, ○ wants doing, · not today.
fn mark(st: Style, today: &Value) -> String {
    if today["done"] == true {
        st.green("✓")
    } else if today["skipped"] == true {
        st.dim("–")
    } else if today["due"] == true {
        st.yellow("○")
    } else {
        st.dim("·")
    }
}

/// `3/8` for counted habits, `2/3 this week` for weekly ones.
fn progress(st: Style, h: &Value) -> String {
    let stats = &h["stats"];
    let target = h["target"].as_i64().unwrap_or(1);
    let count = stats["today"]["count"].as_i64().unwrap_or(0);
    let mut parts = Vec::new();
    if target > 1 {
        parts.push(format!("{count}/{target}"));
    }
    if let Some(n) = h["schedule"]["per_week"].as_i64() {
        parts.push(format!(
            "{}/{n} this week",
            stats["week_done"].as_i64().unwrap_or(0)
        ));
    }
    if stats["today"]["skipped"] == true {
        parts.push("skipped".into());
    }
    st.dim(&parts.join(", "))
}

pub fn list(ctx: &Ctx, a: ListArgs) -> Done {
    let today = today_or(a.date.as_deref())?;
    let space = resolve::space(ctx, a.space.as_deref())?;
    let list = habits(
        ctx,
        space.as_ref().and_then(|s| s["id"].as_str()),
        a.all,
        today,
    )?;
    let st = ctx.style;
    let found = json!({ "today": today.to_string(), "habits": list });
    ctx.out.show(&found, || {
        if list.is_empty() {
            return "No habits yet. Add one: slate habit add Read".into();
        }
        let rows: Vec<Vec<String>> = list
            .iter()
            .map(|h| {
                let mut row = vec![mark(st, &h["stats"]["today"])];
                if space.is_none() {
                    row.push(st.dim(h["space_key"].as_str().unwrap_or_default()));
                }
                let name = h["name"].as_str().unwrap_or_default();
                row.push(if h["archived"] == true {
                    st.dim(&format!("{name} (archived)"))
                } else {
                    st.bold(name)
                });
                row.push(streak_text(st, &h["stats"]));
                row.push(progress(st, h));
                row
            })
            .collect();
        table(&rows)
    });
    Ok(())
}

pub fn run(ctx: &Ctx, cmd: Command) -> Done {
    match cmd {
        Command::Add(a) => add(ctx, a),
        Command::Edit(a) => edit(ctx, a),
        Command::Rm(w) => rm(ctx, &w),
        Command::Restore { habit } => restore(ctx, &habit),
        Command::Done { day, count } => tick(ctx, &day, Tick::Done(count)),
        Command::Skip(day) => tick(ctx, &day, Tick::Skip),
        Command::Undo(day) => tick(ctx, &day, Tick::Undo),
        Command::Log { which, weeks } => log(ctx, &which, weeks),
        Command::Minutes { which, length } => minutes(ctx, &which, &length),
        Command::Archive(w) => archive(ctx, &w, true),
        Command::Unarchive(w) => archive(ctx, &w, false),
    }
}

fn weekday_number(word: &str) -> Result<u8, Fail> {
    let w = word.trim().to_ascii_lowercase();
    DAYS.iter()
        .position(|d| w.len() >= 2 && (d.starts_with(&w) || w.starts_with(d)))
        .map(|n| n as u8 + 1)
        .ok_or_else(|| Fail::new(format!("{word:?} isn't a weekday; use mon, tue, … sun")))
}

/// When a habit is due, from --days or --per-week; `None` with neither.
fn schedule(days: &[String], per_week: Option<u8>) -> Result<Option<Value>, Fail> {
    if let Some(n) = per_week {
        return Ok(Some(match n {
            7 => json!({ "every": "day" }),
            n => json!({ "per_week": n }),
        }));
    }
    if days.is_empty() {
        return Ok(None);
    }
    let mut nums = days
        .iter()
        .map(|d| weekday_number(d))
        .collect::<Result<Vec<u8>, Fail>>()?;
    nums.sort_unstable();
    nums.dedup();
    Ok(Some(match nums.len() {
        7 => json!({ "every": "day" }),
        _ => json!({ "days": nums }),
    }))
}

/// An icon's name as slate keeps it, checked.
fn icon_name(given: &str) -> Result<String, Fail> {
    let i = given.trim().to_ascii_lowercase();
    if !valid_icon(&i) {
        return Err(Fail::new(format!(
            "{i:?} isn't an icon name; use lowercase letters, digits and -, like book"
        )));
    }
    Ok(i)
}

fn edit(ctx: &Ctx, a: EditArgs) -> Done {
    let today = dates::habit_today();
    let habit = find(ctx, &a.which, today)?;
    let id = habit["id"].as_str().unwrap_or_default();
    let mut body = json!({});
    if let Some(n) = &a.name {
        let n = n.trim();
        if n.is_empty() {
            return Err("the name can't be empty".into());
        }
        body["name"] = json!(n);
    }
    if let Some(s) = schedule(&a.days, a.per_week)? {
        body["schedule"] = s;
    }
    if let Some(t) = a.target {
        body["target"] = json!(t);
    }
    if let Some(n) = &a.notes {
        body["notes"] = json!(n);
    }
    if let Some(d) = &a.starts {
        let day = dates::flag(d, today)?.ok_or_else(|| Fail::new("a habit needs a start day"))?;
        body["starts"] = json!(day.to_string());
    }
    if let Some(c) = &a.color {
        body["color"] = json!(hue(c));
    }
    match a.icon.as_deref() {
        None => {}
        Some("none") => body["icon"] = json!(""),
        Some(i) => body["icon"] = json!(icon_name(i)?),
    }
    if let Some(area) = &a.area {
        body["interest_id"] = crate::areas::flag(ctx, area)?;
    }
    if body == json!({}) {
        return Err("nothing to change; see slate habit edit --help".into());
    }
    let updated = ctx
        .api
        .patch(&format!("/api/habits/{}?today={today}", enc(id)), &body)?;
    let st = ctx.style;
    ctx.out.show(&updated, || {
        format!(
            "Updated habit {}  {}",
            st.bold(updated["name"].as_str().unwrap_or_default()),
            st.dim(&schedule_text(&updated))
        )
    });
    Ok(())
}

fn rm(ctx: &Ctx, w: &Which) -> Done {
    let habit = find(ctx, w, dates::habit_today())?;
    let out = ctx
        .api
        .tool("delete_habit", &json!({ "habit": habit["id"] }))?;
    let name = habit["name"].as_str().unwrap_or_default();
    ctx.out.show(&out, || {
        format!("Deleted habit {name}. slate habit restore {name:?} brings it back.")
    });
    Ok(())
}

fn restore(ctx: &Ctx, habit: &str) -> Done {
    let args = json!({ "habit": habit, "restore": true });
    let back = ctx.api.tool("delete_habit", &args)?;
    let st = ctx.style;
    ctx.out.show(&back, || {
        let name = st.bold(back["name"].as_str().unwrap_or_default());
        format!("Restored habit {name}")
    });
    Ok(())
}

fn add(ctx: &Ctx, a: AddArgs) -> Done {
    let AddArgs {
        name,
        space,
        days,
        per_week,
        target,
        notes,
        color,
        icon,
        area,
    } = a;
    let name = name.trim();
    if name.is_empty() {
        return Err("the habit needs a name".into());
    }
    let schedule = schedule(&days, per_week)?.unwrap_or_else(|| json!({ "every": "day" }));
    let icon = icon.map(|i| icon_name(&i)).transpose()?;
    let space = resolve::need_space(ctx, space.as_deref())?;
    let space_id = space["id"].as_str().unwrap_or_default();
    let today = dates::habit_today();
    let existing = habits(ctx, Some(space_id), true, today)?;
    if existing.iter().any(|h| {
        h["name"]
            .as_str()
            .is_some_and(|n| n.eq_ignore_ascii_case(name))
    }) {
        return Err(Fail::new(format!("there's already a habit {name:?}")));
    }
    let last = existing
        .iter()
        .filter_map(|h| h["position"].as_str())
        .max()
        .unwrap_or("");
    let mut body = json!({
        "space_id": space_id,
        "name": name,
        "schedule": schedule,
        "target": target.unwrap_or(1),
        "starts": today.to_string(),
        "position": order::after(last).unwrap_or_default(),
    });
    if let Some(n) = notes {
        body["notes"] = json!(n);
    }
    if let Some(c) = color {
        body["color"] = json!(hue(&c));
    }
    if let Some(i) = icon {
        body["icon"] = json!(i);
    }
    if let Some(i) = area {
        body["interest_id"] = crate::areas::flag(ctx, &i)?;
    }
    let made = ctx.api.post(&format!("/api/habits?today={today}"), &body)?;
    let st = ctx.style;
    let key = space["key"].as_str().unwrap_or_default();
    ctx.out.show(&made, || {
        format!(
            "Added habit {} in {key}  {}",
            st.bold(name),
            st.dim(&schedule_text(&made))
        )
    });
    Ok(())
}

/// The server's rule for an icon name, checked here for a plainer error.
fn valid_icon(s: &str) -> bool {
    s.len() <= 32
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

enum Tick {
    Done(Option<u16>),
    Skip,
    Undo,
}

fn tick(ctx: &Ctx, d: &Day, how: Tick) -> Done {
    let today = dates::habit_today();
    let date = today_or(d.date.as_deref())?;
    let habit = find(ctx, &d.which, today)?;
    let id = habit["id"].as_str().unwrap_or_default();
    // How the day stands now, for adding one to its count.
    let then = if date == today {
        habit.clone()
    } else {
        ctx.api
            .get(&format!("/api/habits/{}?today={date}&history=0", enc(id)))?
    };
    let count = then["stats"]["today"]["count"].as_i64().unwrap_or(0);
    let target = habit["target"].as_i64().unwrap_or(1);
    let body = match how {
        Tick::Done(Some(n)) => json!({ "count": n }),
        // A plain habit ticked twice stays at one.
        Tick::Done(None) if target == 1 && count >= 1 => json!({ "count": count }),
        Tick::Done(None) => json!({ "count": (count + 1).min(999) }),
        Tick::Skip => json!({ "skipped": true }),
        Tick::Undo => json!({ "count": 0, "skipped": false }),
    };
    let after = ctx.api.put(
        &format!("/api/habits/{}/checkins/{date}?today={today}", enc(id)),
        &body,
    )?;
    let st = ctx.style;
    let shown = json!({ "date": date.to_string(), "habit": after });
    ctx.out.show(&shown, || {
        let name = st.bold(after["name"].as_str().unwrap_or_default());
        let when = if date == today {
            String::new()
        } else {
            format!(" for {}", dates::short(date, today).0)
        };
        let new_count = body["count"].as_i64().unwrap_or(0);
        let what = match how {
            Tick::Skip => format!("Skipped {name}{when}"),
            Tick::Undo => format!("Cleared {name}{when}"),
            Tick::Done(_) if target > 1 => format!("{name} {new_count}/{target}{when}"),
            Tick::Done(_) => format!("Done {name}{when}"),
        };
        format!("{what}  {}", streak_text(st, &after["stats"]))
    });
    Ok(())
}

fn minutes(ctx: &Ctx, w: &Which, length: &str) -> Done {
    let minutes = crate::estimate::length(length)?;
    if minutes == 0 {
        return Err("a session takes at least a minute; use none to clear it".into());
    }
    let today = dates::habit_today();
    let habit = find(ctx, w, today)?;
    let id = habit["id"].as_str().unwrap_or_default();
    let updated = ctx.api.patch(
        &format!("/api/habits/{}?today={today}", enc(id)),
        &json!({ "minutes": minutes }),
    )?;
    let st = ctx.style;
    ctx.out.show(&updated, || {
        let name = st.bold(updated["name"].as_str().unwrap_or_default());
        match updated["minutes"].as_i64() {
            Some(m) => format!("{name} takes {} a session", crate::estimate::show(m)),
            None => format!("{name} has no length now"),
        }
    });
    Ok(())
}

fn archive(ctx: &Ctx, w: &Which, archived: bool) -> Done {
    let today = dates::habit_today();
    let habit = find(ctx, w, today)?;
    let id = habit["id"].as_str().unwrap_or_default();
    let updated = ctx.api.patch(
        &format!("/api/habits/{}?today={today}", enc(id)),
        &json!({ "archived": archived }),
    )?;
    let st = ctx.style;
    ctx.out.show(&updated, || {
        let name = st.bold(updated["name"].as_str().unwrap_or_default());
        if archived {
            format!("Archived {name}")
        } else {
            format!("Brought back {name}")
        }
    });
    Ok(())
}

/// One cell of the grid: ■ done, ▪ some, – skipped, · nothing.
fn cell(st: Style, day: Option<&Value>, target: i64) -> String {
    let Some(d) = day else {
        return st.dim("·");
    };
    let count = d["count"].as_i64().unwrap_or(0);
    if d["skipped"] == true {
        st.dim("–")
    } else if count >= target {
        st.green("■")
    } else if count > 0 {
        st.green("▪")
    } else {
        st.dim("·")
    }
}

fn log(ctx: &Ctx, w: &Which, weeks: u16) -> Done {
    let today = dates::habit_today();
    let habit = find(ctx, w, today)?;
    let id = habit["id"].as_str().unwrap_or_default();
    // From the Monday `weeks` weeks back to today.
    let back = i64::from(today.weekday().to_monday_zero_offset()) + 7 * (i64::from(weeks) - 1);
    let full = ctx.api.get(&format!(
        "/api/habits/{}?today={today}&history={}",
        enc(id),
        back + 1
    ))?;
    let st = ctx.style;
    ctx.out.show(&full, || {
        let target = full["target"].as_i64().unwrap_or(1);
        let checkins = full["checkins"].as_array().cloned().unwrap_or_default();
        let on = |d: Date| {
            let key = d.to_string();
            checkins.iter().find(|c| c["date"].as_str() == Some(&key))
        };
        let first = today
            .checked_sub(jiff::Span::new().days(back))
            .unwrap_or(today);
        let mut lines = vec![format!(
            "{}  {}",
            st.bold(full["name"].as_str().unwrap_or_default()),
            st.dim(&schedule_text(&full))
        )];
        for (row, name) in ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
            .iter()
            .enumerate()
        {
            let mut line = format!("{name} ");
            for week in 0..i64::from(weeks) {
                let d = first
                    .checked_add(jiff::Span::new().days(week * 7 + row as i64))
                    .unwrap_or(first);
                line.push(' ');
                line.push_str(&if d > today {
                    " ".into()
                } else {
                    cell(st, on(d), target)
                });
            }
            lines.push(line.trim_end().to_owned());
        }
        let stats = &full["stats"];
        let unit = stats["unit"].as_str().unwrap_or("day");
        let mut summary = format!(
            "Streak {}, best {}",
            streak_text(st, stats),
            match stats["best"].as_i64().unwrap_or(0) {
                1 => format!("1 {unit}"),
                n => format!("{n} {unit}s"),
            }
        );
        if let Some(r) = stats["rate"].as_f64() {
            summary.push_str(&format!(", {}% of the last 30 days", (r * 100.0).round()));
        }
        lines.push(summary);
        lines.join("\n")
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_names() {
        assert!(valid_icon("book"));
        assert!(valid_icon("arrow-up"));
        assert!(!valid_icon(""));
        assert!(!valid_icon("-x"));
        assert!(!valid_icon("a b"));
    }

    #[test]
    fn weekdays() {
        assert_eq!(weekday_number("mon").unwrap(), 1);
        assert_eq!(weekday_number("Sunday").unwrap(), 7);
        assert_eq!(weekday_number("th").unwrap(), 4);
        assert!(weekday_number("t").is_err());
        assert!(weekday_number("funday").is_err());
    }

    #[test]
    fn schedules_read_plainly() {
        let h = |s: Value, t: i64| json!({"schedule": s, "target": t});
        assert_eq!(schedule_text(&h(json!({"every": "day"}), 1)), "every day");
        assert_eq!(
            schedule_text(&h(json!({"days": [1, 3, 5]}), 1)),
            "mon wed fri"
        );
        assert_eq!(
            schedule_text(&h(json!({"per_week": 3}), 8)),
            "3× a week, 8× a day"
        );
    }

    #[test]
    fn picks_by_name() {
        let list = vec![
            json!({"name": "Read"}),
            json!({"name": "Run"}),
            json!({"name": "Running club"}),
        ];
        assert_eq!(pick(&list, "read").unwrap()["name"], "Read");
        assert_eq!(pick(&list, "run").unwrap()["name"], "Run");
        assert_eq!(pick(&list, "runn").unwrap()["name"], "Running club");
        assert!(pick(&list, "r").is_err());
        assert!(pick(&list, "swim").is_err());
    }
}
