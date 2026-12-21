//! `slate timer start|stop` and `slate time ls|add|edit|rm`: time spent on
//! tasks. Several tasks can be timed at once, one timer each. A task's
//! entries are numbered newest
//! first, as `slate time ls PER-12` shows them, and edit and rm take
//! those numbers.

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
pub enum TimerCommand {
    /// Start timing a task, beside any timers already running.
    Start {
        /// Its short id, like PER-12.
        task: String,
        /// What the time is for.
        #[arg(short, long)]
        message: Option<String>,
        /// Stop the other timers first.
        #[arg(short, long)]
        switch: bool,
    },
    /// Stop one task's timer, or every timer when no task is given.
    Stop {
        /// Its short id, like PER-12.
        task: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Where time went: today, or --on, --from/--to, --week. With a task
    /// and no days, all its entries, numbered for edit and rm.
    #[command(visible_alias = "list")]
    Ls(LsArgs),
    /// Add time after the fact: slate time add PER-12 1h30m, or
    /// --start 9:00 --end 10:30 --on yesterday.
    Add(AddArgs),
    /// Fix an entry: slate time edit PER-12 1 --start 9:15
    Edit(EditArgs),
    /// Delete entries: slate time rm PER-12 2
    #[command(visible_alias = "delete")]
    Rm {
        /// Its short id, like PER-12.
        task: String,
        /// Entry numbers, as slate time ls PER-12 shows them (1 is the newest).
        #[arg(required = true)]
        entries: Vec<usize>,
    },
}

#[derive(Debug, Args)]
pub struct LsArgs {
    /// Only this task (PER-12).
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
    /// Its short id, like PER-12.
    task: String,
    /// How long: 90m, 1h, 1h30m, 1.5h, 1:30 or 45 (minutes).
    duration: Option<String>,
    /// When it started: 9:00, 2:30pm.
    #[arg(long)]
    start: Option<String>,
    /// When it ended: 10:30, 5pm. Default: now (or start + duration).
    #[arg(long)]
    end: Option<String>,
    /// The day: today, yesterday, mon, dec 3. Default: today.
    #[arg(long, value_name = "DAY")]
    on: Option<String>,
    /// What the time was for.
    #[arg(short, long)]
    message: Option<String>,
}

#[derive(Debug, Args)]
pub struct EditArgs {
    /// Its short id, like PER-12.
    task: String,
    /// The entry's number, as slate time ls PER-12 shows it (1 is the newest).
    entry: usize,
    /// New start: 9:15, 2:30pm (on the entry's day, or --on).
    #[arg(long)]
    start: Option<String>,
    /// New end: 10:30, 5pm.
    #[arg(long)]
    end: Option<String>,
    /// New length, keeping the start: 45m, 1h.
    #[arg(long, value_name = "DURATION", conflicts_with = "end")]
    duration: Option<String>,
    /// The day for --start and --end.
    #[arg(long, value_name = "DAY")]
    on: Option<String>,
    /// New note.
    #[arg(short, long)]
    message: Option<String>,
}

pub fn run_timer(ctx: &Ctx, c: Option<TimerCommand>) -> Done {
    match c {
        None => status(ctx),
        Some(TimerCommand::Start {
            task,
            message,
            switch,
        }) => start(ctx, &task, message, switch),
        Some(TimerCommand::Stop { task: None }) => stop(ctx),
        Some(TimerCommand::Stop { task: Some(task) }) => stop_one(ctx, &task),
    }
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

/// The task's short id and title, for a line about an entry.
fn whose(st: Style, e: &Value) -> String {
    format!(
        "{}  {}",
        st.bold(e["task"].as_str().unwrap_or("?")),
        e["task_title"].as_str().unwrap_or("")
    )
}

/// `slate timer`: every running timer, the one started last first.
fn status(ctx: &Ctx) -> Done {
    let r = ctx.api.get("/api/timer")?;
    let st = ctx.style;
    let timers = r["timers"].as_array().cloned().unwrap_or_default();
    ctx.out.show(&r, || {
        if timers.is_empty() {
            return "No timer running. Start one: slate timer start <task>".into();
        }
        let today = dates::today();
        timers
            .iter()
            .map(|e| {
                format!(
                    "{} {}  {} since {}",
                    st.green("●"),
                    whose(st, e),
                    st.bold(&length(e["duration_ms"].as_i64().unwrap_or(0))),
                    clock(e["started_at"].as_i64().unwrap_or(0), today)
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    });
    Ok(())
}

fn stopped_line(st: Style, e: &Value) -> String {
    format!(
        "Stopped {} after {}",
        whose(st, e),
        length(e["duration_ms"].as_i64().unwrap_or(0))
    )
}

/// `slate timer start PER-12`, with `--switch` to stop the others.
fn start(ctx: &Ctx, task: &str, note: Option<String>, switch: bool) -> Done {
    let task = get(ctx, task)?;
    let id = task["id"].as_str().unwrap_or_default();
    let r = ctx.api.post(
        &format!("/api/tasks/{}/timer", enc(id)),
        &json!({ "note": note.unwrap_or_default(), "switch": switch }),
    )?;
    let st = ctx.style;
    ctx.out.show(&r, || {
        let mut lines: Vec<String> = r["stopped"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|e| stopped_line(st, e))
            .collect();
        lines.push(format!(
            "{} Timing {}",
            st.green("●"),
            whose(st, &r["started"])
        ));
        lines.join("\n")
    });
    Ok(())
}

/// `slate t PER-12`: starts timing PER-12 beside the others, or stops its
/// timer when it runs. `--switch` stops the others first. A bare `slate t`
/// stops every timer.
pub fn toggle(ctx: &Ctx, task: Option<String>, note: Option<String>, switch: bool) -> Done {
    let Some(task) = task else {
        return stop(ctx);
    };
    let found = get(ctx, &task)?;
    let timed = found["time"]["running"] == true;
    if timed && !switch {
        return stop_one(ctx, &task);
    }
    start(ctx, &task, note, switch)
}

/// `slate timer stop`: every timer.
fn stop(ctx: &Ctx) -> Done {
    let r = ctx.api.post("/api/timer/stop", &json!({}))?;
    let st = ctx.style;
    ctx.out.show(&r, || {
        // Servers before several timers send only `stopped`.
        let all: Vec<Value> = match r["all"].as_array() {
            Some(all) => all.clone(),
            None => r["stopped"]
                .as_object()
                .map(|_| r["stopped"].clone())
                .into_iter()
                .collect(),
        };
        if all.is_empty() {
            return "No timer was running.".into();
        }
        all.iter()
            .map(|e| stopped_line(st, e))
            .collect::<Vec<_>>()
            .join("\n")
    });
    Ok(())
}

/// `slate timer stop PER-12`: that task's timer only.
fn stop_one(ctx: &Ctx, task: &str) -> Done {
    let found = get(ctx, task)?;
    let id = found["id"].as_str().unwrap_or_default();
    let r = ctx
        .api
        .post(&format!("/api/tasks/{}/timer/stop", enc(id)), &json!({}))?;
    let st = ctx.style;
    let key = found["identifier"].as_str().unwrap_or(task).to_owned();
    ctx.out.show(&r, || match r["stopped"].as_object() {
        None => format!("No timer was running on {key}."),
        Some(_) => stopped_line(st, &r["stopped"]),
    });
    Ok(())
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
            let end = match e["ended_at"].as_i64() {
                Some(end) => at(end)
                    .map(|z| z.strftime("%H:%M").to_string())
                    .unwrap_or_default(),
                None => st.green("now ●"),
            };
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
    let running = t["running"] == true;
    if total == 0 && !running {
        return None;
    }
    let mut line = format!("{} {}", st.bold("Time"), length(own));
    if total != own {
        line.push_str(&st.dim(&format!(" · {} with subtasks", length(total))));
    }
    if running {
        line.push_str(&format!(" · {}", st.green("● timing")));
    }
    Some(line)
}

fn task_entries(ctx: &Ctx, key: &str) -> Done {
    let task = get(ctx, key)?;
    let entries = numbered(&task);
    let value = json!({
        "task": task["identifier"],
        "own_ms": task["time"]["own_ms"],
        "total_ms": task["time"]["total_ms"],
        "entries": entries,
    });
    let st = ctx.style;
    ctx.out.show(&value, || {
        let head = format!(
            "{}  {}",
            st.bold(task["identifier"].as_str().unwrap_or("?")),
            task["title"].as_str().unwrap_or("")
        );
        if entries.is_empty() {
            let id = task["identifier"].as_str().unwrap_or("?");
            return format!(
                "{head}\nNo time yet: slate timer start {id}, or slate time add {id} 30m"
            );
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
    let mut path = format!("/api/time?from={from}&to={to}");
    if let Some(task) = &a.task {
        path.push_str(&format!("&task={}", enc(task.trim())));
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
    let mut by: Vec<(Value, i64, bool)> = Vec::new();
    for e in &entries {
        let ms = e["in_range_ms"].as_i64().unwrap_or(0);
        let running = e["running"] == true;
        match by.iter_mut().find(|(k, _, _)| k["task_id"] == e["task_id"]) {
            Some(row) => {
                row.1 += ms;
                row.2 |= running;
            }
            None => by.push((e.clone(), ms, running)),
        }
    }
    by.sort_by_key(|b| std::cmp::Reverse(b.1));
    let rows: Vec<Vec<String>> = by
        .iter()
        .map(|(e, ms, running)| {
            vec![
                format!("  {}", st.bold(e["task"].as_str().unwrap_or("?"))),
                e["task_title"].as_str().unwrap_or("").to_owned(),
                format!(
                    "{}{}",
                    length(*ms),
                    if *running {
                        st.green(" ●")
                    } else {
                        String::new()
                    }
                ),
            ]
        })
        .collect();
    // Timers that overlapped each count in full; say the clock time too.
    let clock = r["clock_ms"].as_i64().unwrap_or(total);
    let overlap = if clock < total {
        st.dim(&format!(" · {} on the clock", length(clock)))
    } else {
        String::new()
    };
    // Agents' timers apart from his own.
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

/// Reads a length: 90m, 1h, 1h30m, 1h 30m, 1.5h, 1:30 or 45 (minutes).
pub fn parse_duration(text: &str) -> Option<i64> {
    let t = text.trim().to_ascii_lowercase().replace(' ', "");
    if t.is_empty() {
        return None;
    }
    let minutes: f64 = if let Some((h, m)) = t.split_once(':') {
        let h: u32 = h.parse().ok()?;
        let m: u32 = m.parse().ok().filter(|m| *m < 60)?;
        f64::from(h * 60 + m)
    } else if let Ok(m) = t.parse::<f64>() {
        m
    } else {
        let mut total = 0.0;
        let mut num = String::new();
        let mut seen = false;
        let mut chars = t.chars().peekable();
        while let Some(c) = chars.next() {
            if c.is_ascii_digit() || c == '.' {
                num.push(c);
                continue;
            }
            let mut unit = String::from(c);
            while let Some(&n) = chars.peek() {
                if n.is_ascii_alphabetic() {
                    unit.push(n);
                    chars.next();
                } else {
                    break;
                }
            }
            let n: f64 = num.parse().ok()?;
            num.clear();
            total += match unit.as_str() {
                "h" | "hr" | "hrs" | "hour" | "hours" => n * 60.0,
                "m" | "min" | "mins" | "minute" | "minutes" => n,
                _ => return None,
            };
            seen = true;
        }
        if !num.is_empty() || !seen {
            return None;
        }
        total
    };
    let ms = (minutes * 60_000.0).round() as i64;
    (ms > 0 && ms <= 24 * 3_600_000).then_some(ms)
}

/// Reads a clock time: 9:00, 17:30, 9, 9am, 2:30pm.
pub fn parse_clock(text: &str) -> Option<Time> {
    let t = text.trim().to_ascii_lowercase().replace(' ', "");
    let (t, half) = if let Some(t) = t.strip_suffix("am") {
        (t, Some(false))
    } else if let Some(t) = t.strip_suffix("pm") {
        (t, Some(true))
    } else {
        (t.as_str(), None)
    };
    let (h, m) = match t.split_once(':') {
        Some((h, m)) if m.len() == 2 => (h.parse::<i8>().ok()?, m.parse::<i8>().ok()?),
        None if !t.is_empty() && t.len() <= 2 => (t.parse::<i8>().ok()?, 0),
        _ => return None,
    };
    let h = match half {
        None if (0..24).contains(&h) => h,
        Some(pm) if (1..=12).contains(&h) => h % 12 + if pm { 12 } else { 0 },
        _ => return None,
    };
    Time::new(h, m, 0, 0).ok()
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
                "give two of a length, --start and --end, not all three",
            ));
        }
        _ => {
            return Err(Fail::new(
                "give a length (slate time add PER-12 45m), or --start and --end",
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
        e["ended_at"]
            .as_i64()
            .and_then(at)
            .map(|z| z.strftime("%H:%M").to_string())
            .unwrap_or_else(|| "now".into()),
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
    let start = a.start.as_deref().map(clock_arg).transpose()?;
    let end = a.end.as_deref().map(clock_arg).transpose()?;
    let len = a.duration.as_deref().map(duration_arg).transpose()?;
    if a.on.is_some() && start.is_none() && end.is_none() {
        return Err(Fail::new("with --on, say when: --start or --end"));
    }
    let (s, e) = span(on, start, end, len, now)?;
    let r = ctx.api.post(
        &format!("/api/tasks/{}/time", enc(a.task.trim())),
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
            let id = task["identifier"].as_str().unwrap_or("?");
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
    if let Some(s) = &a.start {
        new_start = ms_at(day, clock_arg(s)?)?;
        body.insert("started_at".into(), json!(new_start));
    }
    if let Some(t) = &a.end {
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
            "nothing to change: give --start, --end, --duration or -m",
        ));
    }
    let id = e["id"].as_str().unwrap_or_default();
    let r = ctx
        .api
        .patch(&format!("/api/time/{}", enc(id)), &Value::Object(body))?;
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
        ctx.api.delete(&format!("/api/time/{}", enc(id)))?;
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
