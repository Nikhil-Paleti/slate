//! `slate today`: what's planned for today, what was planned earlier and
//! isn't done, and what it adds up to. A task that takes several days is on
//! each of them, for an even share of its estimate, and late after the last.

use std::collections::HashSet;

use jiff::civil::Date;
use serde_json::{Value, json};

use crate::out::{Done, Fail, table};
use crate::resolve::{self, enc};
use crate::tasks::OPEN;
use crate::view::{self, Names};
use crate::{Ctx, dates, estimate};

/// Open tasks, in the order they're planned.
#[derive(Debug, Default)]
struct Day {
    /// Planned for a day that's gone.
    late: Vec<Value>,
    /// Planned for today.
    today: Vec<Value>,
    /// Due by today, but planned for later or not at all.
    due: Vec<Value>,
    /// What Late and Today add up to.
    minutes: i64,
}

fn day(planned: Vec<Value>, due: Vec<Value>, today: Date) -> Day {
    let text = |t: &Value, k: &str| t[k].as_str().unwrap_or_default().to_owned();
    let last = |t: &Value| match t["do_until"].as_str() {
        Some(day) => day.to_owned(),
        None => text(t, "do_on"),
    };
    let now = today.to_string();
    let mut planned = planned;
    // What's late by its day, then by time, what has no time last. The sort
    // keeps the rest in the order the server gave: by priority.
    planned.sort_by_key(|t| {
        let at = text(t, "do_at");
        (last(t).min(now.clone()), at.is_empty(), at)
    });
    let ids: HashSet<String> = planned.iter().map(|t| text(t, "id")).collect();
    // A subtask's time is part of its parent's.
    let minutes = planned
        .iter()
        .filter(|t| !ids.contains(&text(t, "parent_id")))
        .filter_map(|t| {
            let days = (t["do_on"].as_str(), t["do_until"].as_str());
            Some(slate_core::dates::share(
                t["estimate"].as_i64()?,
                days.0,
                days.1,
            ))
        })
        .sum();
    let (late, today) = planned.into_iter().partition(|t| last(t) < now);
    Day {
        late,
        today,
        due: due
            .into_iter()
            .filter(|t| !ids.contains(&text(t, "id")))
            .collect(),
        minutes,
    }
}

fn open(ctx: &Ctx, filter: &str) -> Result<Vec<Value>, Fail> {
    let found = ctx
        .api
        .get(&format!("/api/v2/tasks?status={}&{filter}", enc(OPEN)))?;
    Ok(found["tasks"].as_array().cloned().unwrap_or_default())
}

/// `slate today`.
pub fn today(ctx: &Ctx) -> Done {
    let today = dates::today();
    let d = day(
        open(ctx, &format!("do_on_before={today}"))?,
        open(ctx, &format!("due_before={today}"))?,
        today,
    );
    let unplanned = open(ctx, "needs_plan=true")?.len();
    let labels = resolve::labels(ctx)?;
    let topics = resolve::topics(ctx)?;
    let names = Names::new(&labels, &topics);
    let st = ctx.style;
    let found = json!({
        "date": today.to_string(),
        "late": d.late,
        "today": d.today,
        "due": d.due,
        "minutes": d.minutes,
        "needs_plan": unplanned,
    });
    ctx.out.show(&found, || {
        let mut parts = Vec::new();
        for (name, tasks) in [("Late", &d.late), ("Today", &d.today), ("Due", &d.due)] {
            if tasks.is_empty() {
                continue;
            }
            let rows: Vec<Vec<String>> = tasks
                .iter()
                .map(|t| {
                    let mut row = view::row(st, t, &names, today);
                    row[0] = format!("  {}", row[0]);
                    row
                })
                .collect();
            let head = st.bold(&format!("{name} {}", tasks.len()));
            parts.push(format!("{head}\n{}", table(&rows)));
        }
        if parts.is_empty() {
            parts.push("Nothing left for today.".to_owned());
        } else {
            parts.push(format!("{} planned", estimate::show(d.minutes)));
        }
        if unplanned > 0 {
            parts.push(st.dim(&format!(
                "{unplanned} open {} no estimate or day: slate ls --needs-plan",
                if unplanned == 1 {
                    "task has"
                } else {
                    "tasks have"
                }
            )));
        }
        parts.join("\n\n")
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_today_and_due() {
        let t = |id: &str, on: Option<&str>, at: Option<&str>, m: Option<i64>, up: Option<&str>| json!({"id": id, "do_on": on, "do_at": at, "estimate": m, "parent_id": up});
        let ids = |ts: &[Value]| -> Vec<String> {
            ts.iter()
                .map(|t| t["id"].as_str().unwrap().to_owned())
                .collect()
        };
        let today = jiff::civil::date(2026, 12, 23);
        let d = day(
            vec![
                t("any", Some("2026-12-23"), None, Some(30), None),
                t("three", Some("2026-12-23"), Some("15:00"), Some(60), None),
                t("ten", Some("2026-12-23"), Some("10:00"), None, None),
                t("sub", Some("2026-12-23"), None, Some(20), Some("three")),
                t("lone", Some("2026-12-23"), None, Some(5), Some("other")),
                t("old", Some("2026-12-21"), None, Some(15), None),
            ],
            vec![
                t("old", Some("2026-12-21"), None, Some(15), None),
                t("later", Some("2026-12-30"), None, Some(45), None),
            ],
            today,
        );
        assert_eq!(ids(&d.late), ["old"]);
        assert_eq!(ids(&d.today), ["ten", "three", "any", "sub", "lone"]);
        assert_eq!(ids(&d.due), ["later"]);
        assert_eq!(d.minutes, 30 + 60 + 5 + 15);

        let days = |id: &str, on: &str, until: &str, at: Option<&str>| {
            let mut t = t(id, Some(on), at, Some(180), None);
            t["do_until"] = json!(until);
            t
        };
        let d = day(
            vec![
                days("last", "2026-12-21", "2026-12-23", None),
                days("over", "2026-12-20", "2026-12-22", None),
                days("first", "2026-12-23", "2026-12-25", Some("09:00")),
                t("old", Some("2026-12-21"), None, Some(15), None),
            ],
            vec![],
            today,
        );
        assert_eq!(ids(&d.late), ["old", "over"]);
        assert_eq!(ids(&d.today), ["first", "last"], "by time");
        assert_eq!(d.minutes, 60 * 3 + 15);
    }
}
