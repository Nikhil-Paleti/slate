//! When he works: what was made, updated and finished in each hour of each
//! day, his own and his agents' apart, and the busiest day and hours.

use std::collections::{BTreeMap, HashMap};

use jiff::civil::Date;
use serde_json::{Value, json};

use super::Days;
use super::work::{Work, day_of};
use crate::activity::Update;
use crate::habits::{DAY_ENDS_HOUR, server_zone};

/// Up to this many days have a row each; a longer period has one for each
/// day of the week.
const MOST_DAY_ROWS: usize = 14;

/// Fewer changes than this say nothing about when he's busiest.
const ENOUGH: i64 = 8;

/// The hours together that are called the busiest.
const BUSY_HOURS: usize = 3;

const KINDS: [&str; 3] = ["created", "updated", "finished"];

/// 24 counts from 4 AM on, for each of [`KINDS`].
type Counts = [[i64; 24]; 3];

#[derive(Default, Clone)]
struct Row {
    /// How many days of the period it covers.
    days: i64,
    /// `[his, his agents']`.
    counts: [Counts; 2],
    done: i64,
    time_ms: i64,
}

pub struct Event<'a> {
    pub at: i64,
    /// An index into [`KINDS`].
    pub kind: usize,
    pub agent: Option<&'a str>,
}

/// What happened to tasks and notes in the period.
pub fn events<'a>(
    work: &'a HashMap<String, Work>,
    updates: &'a [Update],
    days: &Days,
) -> Vec<Event<'a>> {
    let mut out = Vec::new();
    let mut push = |at: i64, kind: usize, agent: Option<&'a str>| {
        if days.holds(at) {
            out.push(Event { at, kind, agent });
        }
    };
    for w in work.values() {
        // The next turn of a repeating task is slate's doing.
        if !crate::repeats::made(&w.id) {
            push(w.created_at, 0, w.made_by.as_deref());
        }
        if let Some(at) = w.done_at() {
            push(at, 2, w.set_by.as_deref());
        }
    }
    for u in updates.iter().filter(|u| work.contains_key(&u.task)) {
        push(u.at, 1, u.agent.as_deref());
    }
    out
}

/// The hour of a slate day a moment is in: 0 is 4 AM.
fn hour_of(at: i64) -> usize {
    let at = jiff::Timestamp::from_millisecond(at).unwrap_or_default();
    let hour = i64::from(server_zone().to_datetime(at).hour());
    ((hour + 24 - DAY_ENDS_HOUR) % 24) as usize
}

/// The rows of the period's grid, with the time on each (`time`, by day).
/// Weekday rows start on `week_start` (0 is Sunday).
pub fn hours(
    events: &[Event<'_>],
    time: &BTreeMap<Date, i64>,
    days: &Days,
    week_start: i64,
) -> Value {
    let all: Vec<Date> = days.each().collect();
    let by_day = all.len() <= MOST_DAY_ROWS;
    let weekday = |d: Date| i64::from(d.weekday().to_sunday_zero_offset());
    let row_of = |d: Date| -> usize {
        if by_day {
            all.iter().position(|a| *a == d).unwrap_or(0)
        } else {
            ((weekday(d) - week_start).rem_euclid(7)) as usize
        }
    };
    let mut rows = vec![Row::default(); if by_day { all.len() } else { 7 }];
    for d in &all {
        rows[row_of(*d)].days += 1;
        rows[row_of(*d)].time_ms += time.get(d).copied().unwrap_or(0);
    }
    for e in events {
        let row = &mut rows[row_of(day_of(e.at))];
        row.counts[usize::from(e.agent.is_some())][e.kind][hour_of(e.at)] += 1;
        row.done += i64::from(e.kind == 2);
    }
    let list: Vec<Value> = rows
        .iter()
        .enumerate()
        .map(|(n, r)| {
            let named = |who: usize| -> Value {
                KINDS
                    .iter()
                    .zip(r.counts[who])
                    .map(|(k, c)| ((*k).to_owned(), json!(c)))
                    .collect()
            };
            let mut out = json!({
                "days": r.days, "done": r.done, "time_ms": r.time_ms,
                "you": named(0), "agents": named(1),
            });
            if by_day {
                out["day"] = all[n].to_string().into();
            } else {
                out["weekday"] = ((n as i64 + week_start) % 7).into();
            }
            out
        })
        .collect();
    let busy = |who: &[usize]| -> Value {
        let mut out = json!({"all": busiest(&rows, who, &[0, 1, 2])});
        for (n, k) in KINDS.iter().enumerate() {
            out[*k] = busiest(&rows, who, &[n]);
        }
        out
    };
    json!({
        "by": if by_day { "day" } else { "weekday" },
        "first_hour": DAY_ENDS_HOUR,
        "rows": list,
        "busiest": {"both": busy(&[0, 1]), "you": busy(&[0]), "agents": busy(&[1])},
    })
}

/// The busiest day (`row`, or null when two tie) and hours (`from` up to
/// `to`, on the clock), with the share of all changes in those hours, for
/// his changes, his agents' or both (`who`). Null when there are too few to
/// say.
fn busiest(rows: &[Row], who: &[usize], kinds: &[usize]) -> Value {
    let hour = |r: &Row, h: usize| {
        who.iter()
            .flat_map(|w| kinds.iter().map(move |k| r.counts[*w][*k][h]))
            .sum::<i64>()
    };
    let by_hour: Vec<i64> = (0..24)
        .map(|h| rows.iter().map(|r| hour(r, h)).sum())
        .collect();
    let changes: i64 = by_hour.iter().sum();
    if changes < ENOUGH {
        return Value::Null;
    }
    // Weekdays don't all come up as often in a period, so they go by the
    // average day.
    let per_day: Vec<f64> = rows
        .iter()
        .map(|r| (0..24).map(|h| hour(r, h)).sum::<i64>() as f64 / r.days.max(1) as f64)
        .collect();
    let most = per_day.iter().copied().fold(0.0, f64::max);
    let top: Vec<usize> = (0..rows.len()).filter(|n| per_day[*n] == most).collect();
    let (mut start, mut inside) = (0, 0);
    for h in 0..=24 - BUSY_HOURS {
        let n: i64 = by_hour[h..h + BUSY_HOURS].iter().sum();
        if n > inside {
            (start, inside) = (h, n);
        }
    }
    let clock = |h: usize| (h as i64 + DAY_ENDS_HOUR) % 24;
    json!({
        "changes": changes,
        "row": (top.len() == 1).then(|| top[0]),
        "from": clock(start),
        "to": clock(start + BUSY_HOURS),
        "share": (inside * 100 + changes / 2) / changes,
    })
}

/// What each agent did, the busiest first.
pub fn agents(events: &[Event<'_>]) -> Vec<Value> {
    let mut by: BTreeMap<&str, [i64; 3]> = BTreeMap::new();
    for e in events {
        if let Some(agent) = e.agent {
            by.entry(agent).or_default()[e.kind] += 1;
        }
    }
    let mut list: Vec<_> = by.into_iter().collect();
    list.sort_by_key(|(_, n)| -n.iter().sum::<i64>());
    list.into_iter()
        .map(|(name, [created, updated, finished])| {
            json!({"name": name, "created": created, "updated": updated, "finished": finished})
        })
        .collect()
}
