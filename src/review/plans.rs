//! How plans went: what got done on the day it was planned for, and what
//! kept slipping past it.
//!
//! Each day a task was planned for while that day ran is one plan. It was
//! kept if the task was done by the end of the day. So a task moved from
//! Monday, on Monday, to Tuesday and done then is one plan missed and one
//! kept. One that takes several days is one plan, for the last of them: it
//! isn't late before that.

use std::collections::HashMap;

use jiff::civil::Date;
use serde_json::{Value, json};

use super::Days;
use super::work::{Work, day_of};
use crate::activity::Replan;

/// A plan changed again this soon was a slip of the finger.
const MEANT_MS: i64 = 5 * 60 * 1000;

/// Done, or still open, this many days after the first planned day is
/// slipping: one day late is just late.
const SLIPPED_DAYS: i64 = 2;

/// A stretch of time a task was planned for one day, or to be done by it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Plan {
    day: Date,
    from: i64,
    until: i64,
}

/// The days a task was planned for, one after another. From before the
/// record began only the day it had then is known.
fn plans(w: &Work, moves: &[Replan]) -> Vec<Plan> {
    let day = |d: &Option<String>| d.as_deref().and_then(crate::habits::parse_date);
    let mut out: Vec<Plan> = Vec::new();
    let mut from = w.created_at;
    let before = |last: bool, now: Option<Date>| {
        let first = moves.iter().find(|m| m.last == last);
        first.map_or(now, |m| day(&m.old))
    };
    let (mut on, mut last) = (before(false, w.do_on), before(true, w.do_until));
    let ends = moves.iter().map(|m| (m.at, Some(m)));
    for (until, next) in ends.chain([(i64::MAX, None)]) {
        // The last of its days; one before the first means nothing.
        let now = on.map(|on| last.map_or(on, |last| last.max(on)));
        if let Some(day) = now.filter(|_| until - from >= MEANT_MS) {
            match out.last_mut().filter(|p| p.day == day) {
                Some(p) => p.until = until,
                None => out.push(Plan { day, from, until }),
            }
        }
        from = until;
        if let Some(m) = next {
            *(if m.last { &mut last } else { &mut on }) = day(&m.new);
        }
    }
    out
}

/// Every task's planned days, notes and canceled work left out.
pub struct Plans<'a>(Vec<(&'a Work, Vec<Plan>)>);

impl<'a> Plans<'a> {
    pub fn read(
        work: &'a HashMap<String, Work>,
        moves: &HashMap<String, Vec<Replan>>,
    ) -> Plans<'a> {
        let none = Vec::new();
        Plans(
            work.values()
                .filter(|w| !w.note && !w.canceled())
                .map(|w| (w, plans(w, moves.get(&w.id).unwrap_or(&none))))
                .filter(|(_, p)| !p.is_empty())
                .collect(),
        )
    }

    /// How many plans for the period's days were kept, of how many. Only
    /// days since the record began (`since`) can say, so it's null when
    /// there are none, and `from` is the first that counts. What's planned
    /// for `today` and isn't done yet can still be kept, so it's left out.
    pub fn kept(&self, days: &Days, since: i64, today: Date) -> Value {
        let known: Vec<(Date, i64, i64)> = days
            .each()
            .filter(|d| *d <= today)
            .filter_map(|d| crate::timer::days_ms(d, d).ok().map(|(s, e)| (d, s, e)))
            .filter(|(_, start, _)| *start >= since)
            .collect();
        let Some((first, ..)) = known.first() else {
            return Value::Null;
        };
        let (mut planned, mut kept) = (0, 0);
        for (w, plans) in &self.0 {
            for (day, start, end) in &known {
                let on = |p: &Plan| p.day == *day && p.from < *end && p.until > *start;
                if !plans.iter().any(on) {
                    continue;
                }
                let done = w.done_at().is_some_and(|at| at < *end);
                if done || *day < today {
                    planned += 1;
                    kept += i64::from(done);
                }
            }
        }
        json!({"from": first.to_string(), "planned": planned, "kept": kept})
    }

    /// What was done in the period, or still open at its end, days after it
    /// was first planned for: the longest first.
    pub fn slipped(&self, days: &Days, today: Date) -> Vec<Value> {
        let end = days.to.min(today);
        let mut out: Vec<(i64, Value)> = Vec::new();
        for (w, plans) in &self.0 {
            if w.done_at().is_some_and(|at| at < days.start) {
                continue;
            }
            let then: Vec<&Plan> = plans.iter().filter(|p| p.from < days.end).collect();
            let (Some(first), Some(last)) = (then.first(), then.last()) else {
                continue;
            };
            let done = w.done_at().filter(|at| *at < days.end);
            let until = done.map_or(end, day_of);
            let late = i64::from((until - first.day).get_days());
            if late < SLIPPED_DAYS {
                continue;
            }
            let moves = then.windows(2).filter(|p| p[1].day > p[0].day).count();
            let mut item = w.named();
            item["closed_at"] = json!(done);
            item["first_planned"] = first.day.to_string().into();
            item["planned"] = last.day.to_string().into();
            item["days_late"] = late.into();
            item["moves"] = moves.into();
            out.push((late, item));
        }
        out.sort_by(|a, b| {
            let title = |v: &Value| v["title"].as_str().unwrap_or("").to_owned();
            b.0.cmp(&a.0).then_with(|| title(&a.1).cmp(&title(&b.1)))
        });
        out.into_iter().map(|(_, item)| item).collect()
    }
}
