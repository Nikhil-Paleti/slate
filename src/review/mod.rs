//! A review of some days: what was done and where, the time it took, when
//! he works, and how his plans and estimates held up. The app, the `slate`
//! command and the agent tool all show these numbers, so they're worked
//! out here alone. Archived work counts like any other; archive only hides.

use std::collections::HashMap;

use jiff::Span;
use jiff::civil::Date;
use rusqlite::Connection;
use serde_json::{Value, json};

use crate::activity;
use crate::timer::LIVE;

mod estimates;
mod places;
mod plans;
#[cfg(test)]
mod tests;
mod work;

/// Some slate days, first and last included, each from 4 AM to 4 AM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Days {
    pub from: Date,
    pub to: Date,
    /// The same as Unix ms: `[start, end)`.
    pub start: i64,
    pub end: i64,
}

impl Days {
    pub fn new(from: Date, to: Date) -> anyhow::Result<Days> {
        let (start, end) = crate::timer::days_ms(from, to)?;
        Ok(Days {
            from,
            to,
            start,
            end,
        })
    }

    /// The days to compare with: as many from `first` on, or the ones right
    /// before. They stop where these begin.
    pub fn before(&self, first: Option<Date>) -> anyhow::Result<Days> {
        let last = self.from.checked_sub(Span::new().days(1))?;
        let more = Span::new().days((self.to - self.from).get_days());
        match first {
            Some(first) => Days::new(first, first.checked_add(more)?.min(last)),
            None => Days::new(last.checked_sub(more)?, last),
        }
    }

    fn holds(&self, at: i64) -> bool {
        self.start <= at && at < self.end
    }

    fn each(&self) -> impl Iterator<Item = Date> + use<> {
        let to = self.to;
        self.from
            .series(Span::new().days(1))
            .take_while(move |d| *d <= to)
    }
}

/// The review of `days`, beside `before`. `today` is slate's day now, and
/// `only` keeps to some spaces, for an agent limited to them.
pub fn review(
    c: &Connection,
    days: &Days,
    before: &Days,
    today: Date,
    only: Option<&[String]>,
) -> rusqlite::Result<Value> {
    let work = work::load(c, only)?;
    let since = activity::since(c)?;
    let plans = plans::Plans::read(&work, &activity::replans(c, 0)?);

    let time = time_in(c, &work, days)?;
    let found = places::places(c, &work, &time, days, only)?;
    let (estimates, untimed) = estimates::estimates(&work, days);

    // Nothing to compare with from before slate had any tasks.
    let had_work = work.values().any(|w| w.created_at < before.end);
    let previous = if had_work {
        let done = work
            .values()
            .filter(|w| w.done_at().is_some_and(|at| before.holds(at)));
        json!({
            "from": before.from.to_string(),
            "to": before.to.to_string(),
            "done": done.count(),
            "time_ms": time_in(c, &work, before)?.values().sum::<i64>(),
            "plans": plans.kept(before, since, today),
        })
    } else {
        Value::Null
    };
    Ok(json!({
        "from": days.from.to_string(),
        "to": days.to.to_string(),
        "done": found.done,
        "done_by_agents": found.done_by_agents,
        "done_untimed": untimed,
        "canceled": found.canceled,
        "topics_finished": found.topics_finished,
        "time_ms": time.values().sum::<i64>(),
        "previous": previous,
        "spaces": found.spaces,
        "estimates": estimates,
        "plans": plans.kept(days, since, today),
        "slipped": plans.slipped(days, today),
    }))
}

/// The time spent in `days`, by task.
fn time_in(
    c: &Connection,
    work: &HashMap<String, work::Work>,
    days: &Days,
) -> rusqlite::Result<HashMap<String, i64>> {
    let mut stmt = c.prepare(&format!(
        "SELECT e.task_id, sum(max(0, min(e.ended_at, ?2) - max(e.started_at, ?1))) FROM timeentries e
         WHERE {LIVE} AND e.task_id IS NOT NULL AND e.started_at < ?2 AND e.ended_at > ?1
         GROUP BY 1"
    ))?;
    let mut by_task: HashMap<String, i64> = stmt
        .query_map([days.start, days.end], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    by_task.retain(|id, _| work.contains_key(id));
    Ok(by_task)
}
