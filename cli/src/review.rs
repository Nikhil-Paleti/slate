//! `slate review`: how the past week, a year or any other stretch went,
//! with the numbers the app's Review page shows. Archived work counts.

use clap::Args;
use jiff::civil::Date;
use serde_json::Value;

use crate::out::{Done, Fail, Style, table};
use crate::{Ctx, dates, time};

#[derive(Debug, Args)]
pub struct ReviewArgs {
    /// A year, like 2026. Default: the past 7 days.
    #[arg(conflicts_with_all = ["last", "from"])]
    year: Option<i16>,

    /// The last stretch of time up to today: 6m, 12m, 2y, 8w.
    #[arg(long, value_name = "LENGTH", conflicts_with = "from")]
    last: Option<String>,

    /// From this day (2026-01-01, dec 3) to --to or today.
    #[arg(long, value_name = "DAY")]
    from: Option<String>,

    /// The last day, with --from. Default: today.
    #[arg(long, value_name = "DAY", requires = "from")]
    to: Option<String>,

    /// List each task done, not just the counts.
    #[arg(short, long)]
    tasks: bool,
}

/// The first day of the period ending today that `6m`, `2y` or `8w` names.
fn back(len: &str, today: Date) -> Result<Date, Fail> {
    let len = len.trim().to_ascii_lowercase();
    let (n, unit) = len.split_at(len.find(|c: char| !c.is_ascii_digit()).unwrap_or(len.len()));
    let n: i64 = n
        .parse()
        .map_err(|_| Fail::new(format!("can't read {len:?}; try 6m, 1y or 8w")))?;
    let span = match unit {
        "d" => jiff::Span::new().days(n),
        "w" => jiff::Span::new().weeks(n),
        "m" => jiff::Span::new().months(n),
        "y" => jiff::Span::new().years(n),
        _ => return Err(Fail::new(format!("can't read {len:?}; try 6m, 1y or 8w"))),
    };
    let start = today
        .checked_sub(span)
        .map_err(|_| Fail::new(format!("{len:?} is too long")))?;
    Ok(dates::add(start, 1))
}

fn day(text: &str) -> Result<Date, Fail> {
    dates::past(text, dates::habit_today()).map_err(Fail::new)
}

pub fn review(ctx: &Ctx, a: ReviewArgs) -> Done {
    let today = dates::habit_today();
    let (from, to) = if let Some(len) = &a.last {
        (back(len, today)?, today)
    } else if let Some(f) = &a.from {
        (
            day(f)?,
            a.to.as_deref().map(day).transpose()?.unwrap_or(today),
        )
    } else if let Some(year) = a.year {
        let from = Date::new(year, 1, 1).map_err(|_| Fail::new(format!("no year {year}")))?;
        let end = Date::new(year, 12, 31).map_err(|_| Fail::new(format!("no year {year}")))?;
        (from, end.min(today))
    } else {
        (dates::add(today, -6), today)
    };
    let mut path = format!("/api/v2/review?from={from}&to={to}");
    // A year is held against the same days of the one before.
    if let Some(year) = a.year {
        path += &format!("&before={}-01-01", year - 1);
    }
    let found = ctx.api.get(&path)?;
    let st = ctx.style;
    ctx.out.show(&found, || text(st, &found, a.tasks));
    Ok(())
}

fn count(n: i64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn num(v: &Value, k: &str) -> i64 {
    v[k].as_i64().unwrap_or(0)
}

fn items<'a>(v: &'a Value, k: &str) -> impl Iterator<Item = &'a Value> {
    v[k].as_array().into_iter().flatten()
}

/// "Dec 16", with its year unless that's this one.
fn day_text(v: &Value) -> String {
    let text = v.as_str().unwrap_or("");
    match text.parse::<Date>() {
        Ok(d) if d.year() == dates::today().year() => d.strftime("%b %-d").to_string(),
        Ok(d) => d.strftime("%b %-d %Y").to_string(),
        Err(_) => text.to_owned(),
    }
}

/// "4 more", "1h 05m less" or "the same", as `write` puts it.
fn compared(now: i64, before: i64, write: impl Fn(i64) -> String) -> String {
    if write(now) == write(before) {
        return "the same".into();
    }
    let more = if now > before { "more" } else { "less" };
    format!("{} {more}", write((now - before).abs()))
}

/// The lines between the first and the spaces: what the counts mean. An
/// older server doesn't send these, and what it leaves out isn't shown.
fn insights(r: &Value) -> Vec<Vec<String>> {
    let mut rows: Vec<(&str, String)> = Vec::new();
    let was = &r["previous"];
    if was.is_object() && num(was, "done") + num(was, "time_ms") > 0 {
        rows.push((
            "Before",
            format!(
                "{} to {}: {} done ({}), {} logged ({})",
                day_text(&was["from"]),
                day_text(&was["to"]),
                num(was, "done"),
                compared(num(r, "done"), num(was, "done"), |n| n.to_string()),
                time::length(num(was, "time_ms")),
                compared(num(r, "time_ms"), num(was, "time_ms"), time::length),
            ),
        ));
    }
    let guess = &r["estimates"];
    let minutes = num(guess, "estimate");
    if minutes > 0 {
        let took = num(guess, "time_ms");
        let off = (took as f64 / (minutes * 60_000) as f64 * 100.0 - 100.0).round() as i64;
        let off = match off {
            0 => "on target".to_owned(),
            1.. => format!("{off}% over"),
            _ => format!("{}% under", -off),
        };
        rows.push((
            "Estimates",
            format!(
                "{} took {}, guessed {}: {off}",
                count(num(guess, "tasks"), "task", "tasks"),
                time::length(took),
                time::length(minutes * 60_000),
            ),
        ));
    }
    let plans = &r["plans"];
    if num(plans, "planned") > 0 {
        rows.push((
            "Plans",
            format!(
                "{} of {} done on the day planned, since {}",
                num(plans, "kept"),
                num(plans, "planned"),
                day_text(&plans["from"]),
            ),
        ));
    }
    let busy = &r["hours"]["busiest"]["you"]["all"];
    if busy.is_object() {
        rows.push((
            "Busiest",
            format!(
                "{:02}:00 to {:02}:00, with {}% of your {} changes",
                num(busy, "from"),
                num(busy, "to"),
                num(busy, "share"),
                num(busy, "changes"),
            ),
        ));
    }
    for a in items(r, "agents") {
        rows.push((
            "Agent",
            format!(
                "{}: {} made, {} updated, {} finished",
                a["name"].as_str().unwrap_or("An agent"),
                num(a, "created"),
                num(a, "updated"),
                num(a, "finished"),
            ),
        ));
    }
    rows.into_iter()
        .map(|(name, text)| vec![name.to_owned(), text])
        .collect()
}

/// How many slipped tasks are named; --json has them all.
const SLIPPED: usize = 5;

/// What was planned and kept moving, the longest first.
fn slipped(st: Style, r: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for t in items(r, "slipped").take(SLIPPED) {
        if out.is_empty() {
            out.extend([String::new(), st.bold("Slipped")]);
        }
        let days = count(num(t, "days_late"), "day", "days");
        let now = if t["closed_at"].is_i64() {
            format!("done {days} later")
        } else if t["planned"] == t["first_planned"] {
            format!("open {days} later")
        } else {
            format!("now {}", day_text(&t["planned"]))
        };
        let planned = format!("planned for {}, {now}", day_text(&t["first_planned"]));
        out.push(format!("  {}  {}", name(st, t), st.dim(&planned)));
    }
    let more = items(r, "slipped").skip(SLIPPED).count();
    if more > 0 {
        out.push(st.dim(&format!("  and {more} more")));
    }
    out
}

fn name(st: Style, t: &Value) -> String {
    let title = t["title"].as_str().unwrap_or("");
    format!("{} {title}", st.dim(t["short_id"].as_str().unwrap_or("")))
}

fn text(st: Style, r: &Value, tasks: bool) -> String {
    let n = |k: &str| num(r, k);
    let mut head = vec![count(n("done"), "task done", "tasks done")];
    if n("done_by_agents") > 0 {
        head.push(format!("{} of them by agents", n("done_by_agents")));
    }
    if n("topics_finished") > 0 {
        head.push(count(
            n("topics_finished"),
            "topic finished",
            "topics finished",
        ));
    }
    if n("canceled") > 0 {
        head.push(format!("{} canceled", n("canceled")));
    }
    head.push(format!("{} logged", time::length(n("time_ms"))));
    let mut out = vec![format!(
        "{} to {}: {}",
        day_text(&r["from"]),
        day_text(&r["to"]),
        head.join(", ")
    )];
    let rows = insights(r);
    if !rows.is_empty() {
        out.extend([String::new(), table(&rows)]);
    }
    for i in items(r, "spaces") {
        let space = i["space"]["name"].as_str().unwrap_or("No space");
        out.push(String::new());
        out.push(format!(
            "{}  {}",
            st.bold(space),
            st.dim(&format!(
                "{} done · {}",
                num(i, "done"),
                time::length(num(i, "time_ms"))
            ))
        ));
        for p in items(i, "topics") {
            let done = p["done"].as_array().cloned().unwrap_or_default();
            let mut topic = p["topic"]["name"].as_str().unwrap_or("No topic").to_owned();
            if p["topic"]["finished_at"].is_i64() {
                topic = format!("{topic} {}", st.green("finished"));
            }
            out.push(format!(
                "  {topic}  {}",
                st.dim(&format!(
                    "{} done · {}",
                    done.len(),
                    time::length(num(p, "time_ms"))
                ))
            ));
            if tasks {
                for t in &done {
                    out.push(format!("    {}", name(st, t)));
                }
            }
        }
    }
    out.extend(slipped(st, r));
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::{back, text};
    use crate::out::Style;
    use jiff::civil::date;
    use serde_json::json;

    #[test]
    fn says_what_the_numbers_mean() {
        let r = json!({
            "from": "2025-12-16", "to": "2025-12-22", "done": 9, "done_by_agents": 2,
            "canceled": 1, "topics_finished": 0, "time_ms": 36_000_000,
            "previous": {"from": "2025-12-09", "to": "2025-12-15", "done": 5, "time_ms": 39_600_000},
            "estimates": {"tasks": 4, "estimate": 240, "time_ms": 18_000_000},
            "plans": {"from": "2025-12-17", "planned": 8, "kept": 6},
            "hours": {"busiest": {"you": {"all": {"changes": 40, "from": 20, "to": 23, "share": 55}}}},
            "agents": [{"name": "Claude", "created": 3, "updated": 7, "finished": 2}],
            "slipped": [
                {"short_id": "7k3m9x2q", "title": "Fix the shelf", "closed_at": null,
                 "first_planned": "2025-12-10", "planned": "2025-12-24", "days_late": 12, "moves": 3},
                {"short_id": "8k3m9x2q", "title": "Call the bank", "closed_at": 5,
                 "first_planned": "2025-12-10", "planned": "2025-12-12", "days_late": 8, "moves": 1}
            ],
            "spaces": [{"space": {"id": "k", "name": "Kernels"}, "done": 9, "time_ms": 36_000_000,
                "topics": [{"topic": null, "done": [], "time_ms": 0}]}]
        });
        assert_eq!(
            text(Style { on: false }, &r, false),
            "\
Dec 16 2025 to Dec 22 2025: 9 tasks done, 2 of them by agents, 1 canceled, 10h 00m logged

Before     Dec 9 2025 to Dec 15 2025: 5 done (4 more), 11h 00m logged (1h 00m less)
Estimates  4 tasks took 5h 00m, guessed 4h 00m: 25% over
Plans      6 of 8 done on the day planned, since Dec 17 2025
Busiest    20:00 to 23:00, with 55% of your 40 changes
Agent      Claude: 3 made, 7 updated, 2 finished

Kernels  9 done · 10h 00m
  No topic  0 done · 0m

Slipped
  7k3m9x2q Fix the shelf  planned for Dec 10 2025, now Dec 24 2025
  8k3m9x2q Call the bank  planned for Dec 10 2025, done 8 days later"
        );
    }

    #[test]
    fn last_stretches_end_today() {
        let today = date(2026, 12, 21);
        assert_eq!(back("6m", today).unwrap(), date(2026, 6, 22));
        assert_eq!(back("1y", today).unwrap(), date(2025, 12, 22));
        assert_eq!(back("2w", today).unwrap(), date(2026, 12, 8));
        assert!(back("6x", today).is_err());
        assert!(back("m", today).is_err());
    }
}
