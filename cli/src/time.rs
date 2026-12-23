//! `slate time ls|add|edit|rm`: time spent on tasks, added by hand. A
//! task's entries are numbered newest first, as `slate time ls 7k3m`
//! shows them, and edit and rm take those numbers.

use clap::{Args, Subcommand};
use jiff::civil::{Date, DateTime, Time};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use serde_json::{Value, json};

use crate::out::{Done, Fail, Style, table};
use crate::resolve::enc;
use crate::tasks::get;
use crate::{Ctx, dates};

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Where time went: today, or --on, --from/--to, --week. With a task
    /// and no days, all its entries, numbered for edit and rm.
    #[command(visible_alias = "list")]
    Ls(LsArgs),
    /// Add time after the fact: slate time add 7k3m 1h30m, or
    /// --from 10:00 --to 16:00 --on yesterday.
    Add(AddArgs),
    /// Fix an entry: slate time edit 7k3m 1 --from 9:15
    Edit(EditArgs),
    /// Delete entries: slate time rm 7k3m 2
    #[command(visible_alias = "delete")]
    Rm {
        /// Its id, like 7k3m9x2q, or the start of it.
        task: String,
        /// Entry numbers, as slate time ls 7k3m shows them (1 is the newest).
        #[arg(required = true)]
        entries: Vec<usize>,
    },
}

#[derive(Debug, Args)]
pub struct LsArgs {
    /// Only this task (7k3m).
    task: Option<String>,
    /// One day: today, yesterday, mon, dec 3, 2026-12-03.
    #[arg(long, value_name = "DAY", conflicts_with_all = ["from", "week"])]
    on: Option<String>,
    /// First day.
    #[arg(long, value_name = "DAY", conflicts_with = "week")]
    from: Option<String>,
    /// Last day, included. Default: today.
    #[arg(long, value_name = "DAY", conflicts_with = "week")]
    to: Option<String>,
    /// This week, Monday to today.
    #[arg(short, long)]
    week: bool,
}

#[derive(Debug, Args)]
pub struct AddArgs {
    /// Its id, like 7k3m9x2q, or the start of it.
    task: String,
    /// How long: 90m, 1h, 1h30m, 1.5h, 1:30 or 45 (minutes).
    duration: Option<String>,
    /// When it started: 9:00, 2:30pm.
    #[arg(long, alias = "start", value_name = "TIME")]
    from: Option<String>,
    /// When it ended: 10:30, 5pm. Default: now (or start + duration).
    #[arg(long, alias = "end", value_name = "TIME")]
    to: Option<String>,
    /// The day: today, yesterday, mon, dec 3. Default: today.
    #[arg(long, value_name = "DAY")]
    on: Option<String>,
    /// What the time was for.
    #[arg(short, long)]
    message: Option<String>,
}

#[derive(Debug, Args)]
pub struct EditArgs {
    /// Its id, like 7k3m9x2q, or the start of it.
    task: String,
    /// The entry's number, as slate time ls 7k3m shows it (1 is the newest).
    entry: usize,
    /// New start: 9:15, 2:30pm (on the entry's day, or --on).
    #[arg(long, alias = "start", value_name = "TIME")]
    from: Option<String>,
    /// New end: 10:30, 5pm.
    #[arg(long, alias = "end", value_name = "TIME")]
    to: Option<String>,
    /// New length, keeping the start: 45m, 1h.
    #[arg(long, value_name = "DURATION", conflicts_with = "to")]
    duration: Option<String>,
    /// The day for --from and --to.
    #[arg(long, value_name = "DAY")]
    on: Option<String>,
    /// New note.
    #[arg(short, long)]
    message: Option<String>,
}

pub fn run(ctx: &Ctx, c: Command) -> Done {
    match c {
        Command::Ls(a) => ls(ctx, a),
        Command::Add(a) => add(ctx, a),
        Command::Edit(a) => edit(ctx, a),
        Command::Rm { task, entries } => rm(ctx, &task, &entries),
    }
}

/// 2h 05m, 25m.
pub fn length(ms: i64) -> String {
    let m = (ms.max(0) + 30_000) / 60_000;
    if m >= 60 {
        format!("{}h {:02}m", m / 60, m % 60)
    } else {
        format!("{m}m")
    }
}

fn zone() -> TimeZone {
    TimeZone::system()
}

fn at(ms: i64) -> Option<ZonedDateTime> {
    Timestamp::from_millisecond(ms)
        .ok()
        .map(|t| t.to_zoned_datetime(zone()))
}

/// 14:05 for today, Dec 3 14:05 for another day.
fn clock(ms: i64, today: Date) -> String {
    match at(ms) {
        Some(z) if z.date() == today => z.strftime("%H:%M").to_string(),
        Some(z) => z.strftime("%b %-d %H:%M").to_string(),
        None => "?".into(),
    }
}

/// When an entry ended: 14:05.
fn end_clock(e: &Value) -> String {
    e["ended_at"]
        .as_i64()
        .and_then(at)
        .map(|z| z.strftime("%H:%M").to_string())
        .unwrap_or_else(|| "?".into())
}

/// The task's short id and title, for a line about an entry.
fn whose(st: Style, e: &Value) -> String {
    format!(
        "{}  {}",
        st.bold(e["task"].as_str().unwrap_or("?")),
        e["task_title"].as_str().unwrap_or("")
    )
}

/// A task's entries, numbered from 1 (the newest).
fn numbered(task: &Value) -> Vec<Value> {
    task["time_entries"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(n, e)| {
            let mut e = e.clone();
            e["n"] = json!(n + 1);
            e
        })
        .collect()
}

/// "9:00–10:30  1h 30m  note" rows for some entries.
fn entry_rows(st: Style, entries: &[Value], today: Date, with_task: bool) -> Vec<Vec<String>> {
    entries
        .iter()
        .map(|e| {
            let started = e["started_at"].as_i64().unwrap_or(0);
            let end = end_clock(e);
            let mut row = Vec::new();
            if let Some(n) = e["n"].as_u64() {
                row.push(format!("  {n}"));
            } else {
                row.push(String::from(" "));
            }
            row.push(format!("{}–{end}", clock(started, today)));
            row.push(length(e["duration_ms"].as_i64().unwrap_or(0)));
            if with_task {
                row.push(st.bold(e["task"].as_str().unwrap_or("?")));
            }
            let note = e["note"].as_str().unwrap_or("");
            row.push(match e["agent"].as_str() {
                Some(agent) if note.is_empty() => st.dim(&format!("by {agent}")),
                Some(agent) => st.dim(&format!("{note} · by {agent}")),
                None => st.dim(note),
            });
            row
        })
        .collect()
}

/// The time line for `slate show`, or nothing when there's no time.
pub fn summary(st: Style, task: &Value) -> Option<String> {
    let t = &task["time"];
    let own = t["own_ms"].as_i64().unwrap_or(0);
    let total = t["total_ms"].as_i64().unwrap_or(0);
    if total == 0 {
        return None;
    }
    let mut line = format!("{} {}", st.bold("Time"), length(own));
    if total != own {
        line.push_str(&st.dim(&format!(" · {} with subtasks", length(total))));
    }
    Some(line)
}

fn task_entries(ctx: &Ctx, key: &str) -> Done {
    let task = get(ctx, key)?;
    let entries = numbered(&task);
    let value = json!({
        "task": task["short_id"],
        "own_ms": task["time"]["own_ms"],
        "total_ms": task["time"]["total_ms"],
        "entries": entries,
    });
    let st = ctx.style;
    ctx.out.show(&value, || {
        let head = format!(
            "{}  {}",
            st.bold(task["short_id"].as_str().unwrap_or("?")),
            task["title"].as_str().unwrap_or("")
        );
        if entries.is_empty() {
            let id = task["short_id"].as_str().unwrap_or("?");
            return format!("{head}\nNo time yet: slate time add {id} 30m");
        }
        let summary = summary(st, &task).unwrap_or_default();
        let rows = entry_rows(st, &entries, dates::today(), false);
        format!("{head}\n{summary}\n{}", table(&rows))
    });
    Ok(())
}

fn day(text: &str) -> Result<Date, Fail> {
    dates::past(text, dates::habit_today()).map_err(Fail::new)
}

/// `slate time ls`.
fn ls(ctx: &Ctx, a: LsArgs) -> Done {
    if let (Some(task), None, None, None, false) = (&a.task, &a.on, &a.from, &a.to, a.week) {
        return task_entries(ctx, task);
    }
    let today = dates::habit_today();
    let (from, to) = if let Some(on) = &a.on {
        let d = day(on)?;
        (d, d)
    } else if a.week {
        let back = i64::from(today.weekday().to_monday_zero_offset());
        (dates::add(today, -back), today)
    } else {
        let to = a.to.as_deref().map(day).transpose()?.unwrap_or(today);
        let from = a.from.as_deref().map(day).transpose()?.unwrap_or(to);
        (from, to)
    };
    let mut path = format!("/api/v2/time?from={from}&to={to}");
    if let Some(task) = &a.task {
        path.push_str(&format!("&task={}", crate::tasks::task_id(ctx, task)?));
    }
    let r = ctx.api.get(&path)?;
    let st = ctx.style;
    ctx.out.show(&r, || report_text(st, &r, from, to, today));
    Ok(())
}

fn report_text(st: Style, r: &Value, from: Date, to: Date, today: Date) -> String {
    let span = if from == to {
        if from == today {
            "Today".to_owned()
        } else {
            from.strftime("%a %b %-d").to_string()
        }
    } else {
        format!(
            "{} – {}",
            from.strftime("%a %b %-d"),
            to.strftime("%a %b %-d")
        )
    };
    let entries = r["entries"].as_array().cloned().unwrap_or_default();
    let total = r["total_ms"].as_i64().unwrap_or(0);
    if entries.is_empty() {
        return format!("{span}: no time tracked");
    }
    // By task, most time first.
    let mut by: Vec<(Value, i64)> = Vec::new();
    for e in &entries {
        let ms = e["in_range_ms"].as_i64().unwrap_or(0);
        match by.iter_mut().find(|(k, _)| k["task_id"] == e["task_id"]) {
            Some(row) => row.1 += ms,
            None => by.push((e.clone(), ms)),
        }
    }
    by.sort_by_key(|b| std::cmp::Reverse(b.1));
    let rows: Vec<Vec<String>> = by
        .iter()
        .map(|(e, ms)| {
            vec![
                format!("  {}", st.bold(e["task"].as_str().unwrap_or("?"))),
                e["task_title"].as_str().unwrap_or("").to_owned(),
                length(*ms),
            ]
        })
        .collect();
    // Entries that overlapped each count in full; say the clock time too.
    let clock = r["clock_ms"].as_i64().unwrap_or(total);
    let overlap = if clock < total {
        st.dim(&format!(" · {} on the clock", length(clock)))
    } else {
        String::new()
    };
    // Agents' time apart from his own.
    let agents = r["agent_ms"].as_i64().unwrap_or(0);
    let split = if agents > 0 {
        st.dim(&format!(
            " · you {} · agents {}",
            length(total - agents),
            length(agents)
        ))
    } else {
        String::new()
    };
    let mut out = format!(
        "{} {}{split}{overlap}\n{}",
        st.bold(&format!("{span}:")),
        st.bold(&length(total)),
        table(&rows)
    );
    out.push_str(&format!("\n{}\n", st.dim("Entries")));
    out.push_str(&table(&entry_rows(st, &entries, today, true)));
    out
}

/// Reads a length: 90m, 1h, 1h30m, 1h 30m, 1h30, 1.5h, 1:30 or 45
/// (minutes), as milliseconds, up to a day. Read like estimates
/// (slate_core), but kept to the millisecond.
pub fn parse_duration(text: &str) -> Option<i64> {
    let minutes = slate_core::duration::exact(text, None).ok()?;
    let ms = (minutes * 60_000.0).round() as i64;
    (ms > 0 && ms <= 24 * 3_600_000).then_some(ms)
}

/// Reads a clock time: 9:00, 17:30, 9, 9am, 2:30pm.
pub fn parse_clock(text: &str) -> Option<Time> {
    let (h, m) = slate_core::clock::read_loose(text)?;
    Time::new(i8::try_from(h).ok()?, i8::try_from(m).ok()?, 0, 0).ok()
}

fn ms_at(d: Date, t: Time) -> Result<i64, Fail> {
    let dt = DateTime::from_parts(d, t);
    let z = zone()
        .to_ambiguous_zoned_datetime(dt)
        .compatible()
        .map_err(|e| Fail::new(e.to_string()))?;
    Ok(z.timestamp().as_millisecond())
}

fn clock_arg(text: &str) -> Result<Time, Fail> {
    parse_clock(text).ok_or_else(|| {
        Fail::new(format!(
            "can't read the time {text:?}; try 9:00, 17:30 or 2:30pm"
        ))
    })
}

fn duration_arg(text: &str) -> Result<i64, Fail> {
    parse_duration(text).ok_or_else(|| {
        Fail::new(format!(
            "can't read the length {text:?}; try 90m, 1h, 1h30m, 1.5h or 1:30"
        ))
    })
}

/// Works out an entry's start and end from what was given.
fn span(
    day: Date,
    start: Option<Time>,
    end: Option<Time>,
    length: Option<i64>,
    now: i64,
) -> Result<(i64, i64), Fail> {
    let (s, e) = match (start, end, length) {
        (Some(s), Some(e), None) => {
            let s = ms_at(day, s)?;
            let mut e = ms_at(day, e)?;
            if e <= s {
                // 23:00 to 01:00 runs past midnight.
                e = ms_at(dates::add(day, 1), end.expect("end"))?;
            }
            (s, e)
        }
        (Some(s), None, Some(len)) => {
            let s = ms_at(day, s)?;
            (s, s + len)
        }
        (None, Some(e), Some(len)) => {
            let e = ms_at(day, e)?;
            (e - len, e)
        }
        (None, None, Some(len)) => (now - len, now),
        (Some(_), Some(_), Some(_)) => {
            return Err(Fail::new(
                "give two of a length, --from and --to, not all three",
            ));
        }
        _ => {
            return Err(Fail::new(
                "give a length (slate time add 7k3m 45m), or --from and --to",
            ));
        }
    };
    Ok((s, e))
}

fn entry_line(st: Style, e: &Value) -> String {
    format!(
        "{}  {}–{}  {}",
        whose(st, e),
        clock(e["started_at"].as_i64().unwrap_or(0), dates::today()),
        end_clock(e),
        st.bold(&length(e["duration_ms"].as_i64().unwrap_or(0)))
    )
}

/// `slate time add`.
fn add(ctx: &Ctx, a: AddArgs) -> Done {
    let now = Timestamp::now().as_millisecond();
    let on = match &a.on {
        Some(d) => dates::past(d, dates::today()).map_err(Fail::new)?,
        None => dates::today(),
    };
    let start = a.from.as_deref().map(clock_arg).transpose()?;
    let end = a.to.as_deref().map(clock_arg).transpose()?;
    let len = a.duration.as_deref().map(duration_arg).transpose()?;
    if a.on.is_some() && start.is_none() && end.is_none() {
        return Err(Fail::new("with --on, say when: --from or --to"));
    }
    let (s, e) = span(on, start, end, len, now)?;
    let r = ctx.api.post(
        &format!(
            "/api/v2/tasks/{}/time",
            crate::tasks::task_id(ctx, &a.task)?
        ),
        &json!({ "started_at": s, "ended_at": e, "note": a.message.unwrap_or_default() }),
    )?;
    let st = ctx.style;
    ctx.out.show(&r, || format!("Added {}", entry_line(st, &r)));
    Ok(())
}

/// The entry numbered `n` on a task.
fn nth(task: &Value, n: usize) -> Result<Value, Fail> {
    let entries = numbered(task);
    n.checked_sub(1)
        .and_then(|i| entries.get(i))
        .cloned()
        .ok_or_else(|| {
            let id = task["short_id"].as_str().unwrap_or("?");
            Fail::new(if entries.is_empty() {
                format!("{id} has no time entries")
            } else {
                format!(
                    "no entry {n} on {id}; it has {} (see slate time ls {id})",
                    entries.len()
                )
            })
        })
}

/// `slate time edit`.
fn edit(ctx: &Ctx, a: EditArgs) -> Done {
    let task = get(ctx, &a.task)?;
    let e = nth(&task, a.entry)?;
    let started = e["started_at"].as_i64().unwrap_or(0);
    let day = match &a.on {
        Some(d) => dates::past(d, dates::today()).map_err(Fail::new)?,
        None => at(started).map(|z| z.date()).unwrap_or_else(dates::today),
    };
    let mut body = serde_json::Map::new();
    let mut new_start = started;
    if let Some(s) = &a.from {
        new_start = ms_at(day, clock_arg(s)?)?;
        body.insert("started_at".into(), json!(new_start));
    }
    if let Some(t) = &a.to {
        let mut end = ms_at(day, clock_arg(t)?)?;
        if end < new_start {
            end = ms_at(dates::add(day, 1), clock_arg(t)?)?;
        }
        body.insert("ended_at".into(), json!(end));
    }
    if let Some(d) = &a.duration {
        body.insert("ended_at".into(), json!(new_start + duration_arg(d)?));
    }
    if let Some(m) = a.message {
        body.insert("note".into(), json!(m));
    }
    if body.is_empty() {
        return Err(Fail::new(
            "nothing to change: give --from, --to, --duration or -m",
        ));
    }
    let id = e["id"].as_str().unwrap_or_default();
    let r = ctx
        .api
        .patch(&format!("/api/v2/time/{}", enc(id)), &Value::Object(body))?;
    let st = ctx.style;
    ctx.out
        .show(&r, || format!("Changed {}", entry_line(st, &r)));
    Ok(())
}

/// `slate time rm`.
fn rm(ctx: &Ctx, key: &str, ns: &[usize]) -> Done {
    let task = get(ctx, key)?;
    let picked: Vec<Value> = ns
        .iter()
        .map(|n| nth(&task, *n))
        .collect::<Result<_, _>>()?;
    let mut removed = Vec::new();
    for e in &picked {
        let id = e["id"].as_str().unwrap_or_default();
        ctx.api.delete(&format!("/api/v2/time/{}", enc(id)))?;
        removed.push(json!(id));
    }
    let st = ctx.style;
    ctx.out.show(&json!({ "removed": removed }), || {
        picked
            .iter()
            .map(|e| format!("Deleted {}", entry_line(st, e)))
            .collect::<Vec<_>>()
            .join("\n")
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths() {
        const M: i64 = 60_000;
        for (text, min) in [
            ("90m", 90),
            ("1h", 60),
            ("1h30m", 90),
            ("1h 30m", 90),
            ("1.5h", 90),
            ("1:30", 90),
            ("45", 45),
            ("2 hours", 120),
            ("20 min", 20),
            ("1h30", 90),
        ] {
            assert_eq!(parse_duration(text), Some(min * M), "{text}");
        }
        for bad in ["", "0", "abc", "1x", "25h", "1:75", "h"] {
            assert_eq!(parse_duration(bad), None, "{bad}");
        }
        assert_eq!(length(0), "0m");
        assert_eq!(length(25 * M), "25m");
        assert_eq!(length(125 * M), "2h 05m");
    }

    #[test]
    fn clocks() {
        let t = |h, m| Some(Time::new(h, m, 0, 0).unwrap());
        assert_eq!(parse_clock("9:00"), t(9, 0));
        assert_eq!(parse_clock("17:30"), t(17, 30));
        assert_eq!(parse_clock("9"), t(9, 0));
        assert_eq!(parse_clock("9am"), t(9, 0));
        assert_eq!(parse_clock("12am"), t(0, 0));
        assert_eq!(parse_clock("12pm"), t(12, 0));
        assert_eq!(parse_clock("2:30 pm"), t(14, 30));
        for bad in ["25:00", "9:7", "13pm", "noon", ""] {
            assert_eq!(parse_clock(bad), None, "{bad}");
        }
    }

    #[test]
    fn report_shows_agents_time_apart() {
        const M: i64 = 60_000;
        let today: Date = "2026-12-01".parse().unwrap();
        let entry = |id: &str, ms: i64, agent: Option<&str>| {
            serde_json::json!({
                "task_id": id, "task": "PER-1", "task_title": "Taxes",
                "started_at": 0, "ended_at": ms, "duration_ms": ms,
                "in_range_ms": ms, "note": "", "agent": agent,
            })
        };
        let r = serde_json::json!({
            "total_ms": 80 * M,
            "agent_ms": 20 * M,
            "entries": [entry("a", 60 * M, None), entry("a", 20 * M, Some("Claude"))],
        });
        let text = report_text(Style { on: false }, &r, today, today, today);
        assert!(
            text.starts_with("Today: 1h 20m · you 1h 00m · agents 20m"),
            "{text}"
        );
        assert!(text.contains("by Claude"), "{text}");
        let mine = serde_json::json!({ "total_ms": 60 * M, "entries": [entry("a", 60 * M, None)] });
        let text = report_text(Style { on: false }, &mine, today, today, today);
        assert!(!text.contains("agents"), "{text}");
    }
}
