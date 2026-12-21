//! `slate review`: what got done in a year or a stretch of months, by
//! interest and project, with the time tracked. Archived work counts.

use clap::Args;
use jiff::civil::Date;
use serde_json::Value;

use crate::out::{Done, Fail, Style};
use crate::resolve::{self, enc};
use crate::{Ctx, dates};

#[derive(Debug, Args)]
pub struct ReviewArgs {
    /// A year, like 2026. Default: this year so far.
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

    /// Space key or name. Default: every space.
    #[arg(short, long)]
    space: Option<String>,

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
    } else {
        let year = a.year.unwrap_or(today.year());
        let from = Date::new(year, 1, 1).map_err(|_| Fail::new(format!("no year {year}")))?;
        let end = Date::new(year, 12, 31).map_err(|_| Fail::new(format!("no year {year}")))?;
        (from, end.min(today))
    };
    let mut path = format!("/api/review?from={from}&to={to}");
    let space = resolve::space(ctx, a.space.as_deref().or(Some("all")))?;
    if let Some(id) = space.as_ref().and_then(|s| s["id"].as_str()) {
        path.push_str(&format!("&space={}", enc(id)));
    }
    let found = ctx.api.get(&path)?;
    let st = ctx.style;
    ctx.out.show(&found, || text(st, &found, a.tasks));
    Ok(())
}

fn count(n: i64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn text(st: Style, r: &Value, tasks: bool) -> String {
    let n = |k: &str| r[k].as_i64().unwrap_or(0);
    let mut head = vec![count(n("done"), "task done", "tasks done")];
    if n("projects_finished") > 0 {
        head.push(count(
            n("projects_finished"),
            "project finished",
            "projects finished",
        ));
    }
    if n("canceled") > 0 {
        head.push(format!("{} canceled", n("canceled")));
    }
    head.push(format!("{} tracked", crate::time::length(n("time_ms"))));
    let mut out = vec![format!(
        "{} to {}: {}",
        r["from"].as_str().unwrap_or(""),
        r["to"].as_str().unwrap_or(""),
        head.join(", ")
    )];
    for i in r["interests"].as_array().into_iter().flatten() {
        let name = i["interest"]["name"].as_str().unwrap_or("No interest");
        out.push(String::new());
        out.push(format!(
            "{}  {}",
            st.bold(name),
            st.dim(&format!(
                "{} done · {}",
                i["done"].as_i64().unwrap_or(0),
                crate::time::length(i["time_ms"].as_i64().unwrap_or(0))
            ))
        ));
        for p in i["projects"].as_array().into_iter().flatten() {
            let done = p["done"].as_array().cloned().unwrap_or_default();
            let mut name = p["project"]["name"]
                .as_str()
                .unwrap_or("No project")
                .to_owned();
            if p["project"]["finished_at"].is_i64() {
                name = format!("{name} {}", st.green("finished"));
            }
            out.push(format!(
                "  {name}  {}",
                st.dim(&format!(
                    "{} done · {}",
                    done.len(),
                    crate::time::length(p["time_ms"].as_i64().unwrap_or(0))
                ))
            ));
            if tasks {
                for t in &done {
                    out.push(format!(
                        "    {} {}",
                        st.dim(t["identifier"].as_str().unwrap_or("")),
                        t["title"].as_str().unwrap_or("")
                    ));
                }
            }
        }
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::back;
    use jiff::civil::date;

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
