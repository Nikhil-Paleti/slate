//! Habit streaks: worked out from check-ins, never stored.
//!
//! Days are the calendar days on the device that ticked them (a check-in's
//! `date`). Each day of a habit is done (count reached the target), missed,
//! or passed over: a day the schedule doesn't ask for, a skipped day, and
//! today until it ends. Passed-over days neither add to a streak nor break
//! it. Habits done some number of days a week count in weeks instead: a
//! week is done once it has enough done days.
//!
//! The web app has a TypeScript copy of these rules (`web/src/lib/habits.ts`)
//! tested against the same cases; change both together.

use std::collections::BTreeMap;

use jiff::civil::Date;
use serde::Serialize;
use serde_json::Value;

/// When a habit is meant to be done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Schedule {
    EveryDay,
    /// Weekdays, Monday = 1 ... Sunday = 7.
    Days(Vec<i8>),
    /// Any this many days in a Monday-to-Sunday week.
    PerWeek(i64),
}

impl Schedule {
    /// Reads a stored schedule (see [`crate::model::valid_schedule`]).
    pub fn parse(v: &Value) -> Option<Self> {
        let v = crate::model::valid_schedule(v)?;
        if let Some(days) = v["days"].as_array() {
            return Some(Schedule::Days(
                days.iter()
                    .filter_map(Value::as_i64)
                    .map(|d| d as i8)
                    .collect(),
            ));
        }
        if let Some(n) = v["per_week"].as_i64() {
            return Some(Schedule::PerWeek(n));
        }
        Some(Schedule::EveryDay)
    }

    /// Whether the schedule asks for this day. Every day of the week is
    /// open to a per-week habit.
    pub fn on(&self, d: Date) -> bool {
        match self {
            Schedule::Days(days) => days.contains(&d.weekday().to_monday_one_offset()),
            Schedule::EveryDay | Schedule::PerWeek(_) => true,
        }
    }
}

/// One day's check-in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Day {
    pub count: i64,
    pub skipped: bool,
}

/// Where today stands.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Today {
    pub date: String,
    pub count: i64,
    pub skipped: bool,
    /// The count reached the target.
    pub done: bool,
    /// The habit wants doing today: a scheduled day, or a per-week habit
    /// whose week isn't done yet (or was done today).
    pub due: bool,
}

/// A habit's streaks, as the API shows them.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Stats {
    /// `day` or `week`: what the streaks count.
    pub unit: &'static str,
    pub current: i64,
    pub best: i64,
    /// Share of the last 30 days done (days or weeks, by unit; 4 weeks for
    /// per-week habits), passed-over days left out. Null with nothing to
    /// count yet.
    pub rate: Option<f64>,
    /// Days done this week (Monday to Sunday).
    pub week_done: i64,
    pub today: Today,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    Done,
    Missed,
    Passed,
}

fn next(d: Date) -> Date {
    d.tomorrow().expect("dates stay inside jiff's range")
}

fn back(d: Date, days: i64) -> Date {
    d.checked_sub(jiff::Span::new().days(days))
        .unwrap_or(Date::MIN)
}

/// The Monday that starts `d`'s week.
pub fn week_start(d: Date) -> Date {
    back(d, i64::from(d.weekday().to_monday_one_offset()) - 1)
}

/// Works out a habit's streaks from its check-ins, as of `today`.
/// Check-ins after today don't count yet; nor do days before `starts`, or,
/// without one, before the first check-in.
pub fn stats(
    schedule: &Schedule,
    target: i64,
    starts: Option<Date>,
    days: &BTreeMap<Date, Day>,
    today: Date,
) -> Stats {
    let day = |d: Date| days.get(&d).copied().unwrap_or_default();
    let done = |d: Date| day(d).count >= target;
    let t = day(today);
    let week_done = {
        let mut n = 0;
        let mut d = week_start(today);
        while d <= today {
            n += i64::from(done(d));
            d = next(d);
        }
        n
    };
    let first = starts.or_else(|| days.keys().next().copied());
    let marks = match first {
        Some(first) if first <= today => match schedule {
            Schedule::PerWeek(n) => week_marks(*n, first, today, done, &day),
            _ => day_marks(schedule, first, today, done, &day),
        },
        _ => Vec::new(),
    };

    let (mut run, mut best) = (0, 0);
    for (_, m) in &marks {
        match m {
            Mark::Done => {
                run += 1;
                best = best.max(run);
            }
            Mark::Missed => run = 0,
            Mark::Passed => {}
        }
    }

    let (unit, window) = match schedule {
        Schedule::PerWeek(_) => ("week", week_start(back(today, 28))),
        _ => ("day", back(today, 29)),
    };
    let (mut hit, mut counted) = (0, 0);
    for (_, m) in marks.iter().filter(|(d, _)| *d >= window) {
        match m {
            Mark::Done => (hit, counted) = (hit + 1, counted + 1),
            Mark::Missed => counted += 1,
            Mark::Passed => {}
        }
    }

    let due = match schedule {
        Schedule::PerWeek(n) => week_done < *n || done(today),
        _ => schedule.on(today),
    };
    Stats {
        unit,
        current: run,
        best,
        rate: (counted > 0).then(|| f64::from(hit) / f64::from(counted)),
        week_done,
        today: Today {
            date: today.to_string(),
            count: t.count,
            skipped: t.skipped,
            done: done(today),
            due,
        },
    }
}

/// One mark per day from `first` to `today`.
fn day_marks(
    schedule: &Schedule,
    first: Date,
    today: Date,
    done: impl Fn(Date) -> bool,
    day: &impl Fn(Date) -> Day,
) -> Vec<(Date, Mark)> {
    let mut out = Vec::new();
    let mut d = first;
    while d <= today {
        let mark = if !schedule.on(d) {
            Mark::Passed
        } else if done(d) {
            Mark::Done
        } else if day(d).skipped || d == today {
            Mark::Passed
        } else {
            Mark::Missed
        };
        out.push((d, mark));
        d = next(d);
    }
    out
}

/// One mark per week, dated by its Monday, from `first`'s week to today's.
/// A week is done with `n` done days. The week still under way, the first
/// week (it may start part way through) and a week whose skips made up the
/// shortfall are passed over rather than missed.
fn week_marks(
    n: i64,
    first: Date,
    today: Date,
    done: impl Fn(Date) -> bool,
    day: &impl Fn(Date) -> Day,
) -> Vec<(Date, Mark)> {
    let mut out = Vec::new();
    let mut monday = week_start(first);
    let this_week = week_start(today);
    while monday <= this_week {
        let (mut hits, mut skips) = (0, 0);
        let mut d = monday;
        for _ in 0..7 {
            if d >= first && d <= today {
                hits += i64::from(done(d));
                skips += i64::from(!done(d) && day(d).skipped);
            }
            d = next(d);
        }
        let mark = if hits >= n {
            Mark::Done
        } else if monday == this_week || monday < first || hits + skips >= n {
            Mark::Passed
        } else {
            Mark::Missed
        };
        out.push((monday, mark));
        monday = back(monday, -7);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    /// 2026-12-07 is a Monday.
    fn d(day: i8) -> Date {
        date(2026, 12, day)
    }

    fn ticks(done: &[i8], skipped: &[i8]) -> BTreeMap<Date, Day> {
        let mut m = BTreeMap::new();
        for &x in done {
            m.insert(
                d(x),
                Day {
                    count: 1,
                    skipped: false,
                },
            );
        }
        for &x in skipped {
            m.insert(
                d(x),
                Day {
                    count: 0,
                    skipped: true,
                },
            );
        }
        m
    }

    fn run(s: &Schedule, done: &[i8], skipped: &[i8], today: i8) -> (i64, i64) {
        let st = stats(s, 1, None, &ticks(done, skipped), d(today));
        (st.current, st.best)
    }

    #[test]
    fn daily_streaks() {
        let every = Schedule::EveryDay;
        // Done 7-9, today (10) not yet: still 3.
        assert_eq!(run(&every, &[7, 8, 9], &[], 10), (3, 3));
        assert_eq!(run(&every, &[7, 8, 9, 10], &[], 10), (4, 4));
        // A missed day (9) breaks it; best remembers.
        assert_eq!(run(&every, &[5, 6, 7, 8, 10], &[], 11), (1, 4));
        // A skip passes over.
        assert_eq!(run(&every, &[7, 9, 10], &[8], 10), (3, 3));
        // Missing yesterday breaks it even before today is done.
        assert_eq!(run(&every, &[7, 8], &[], 10), (0, 2));
        assert_eq!(run(&every, &[], &[], 10), (0, 0));
    }

    #[test]
    fn set_days_skip_the_others() {
        // Mon, Wed, Fri: 7, 9, 11, 14. Tue/Thu not asked for.
        let mwf = Schedule::Days(vec![1, 3, 5]);
        assert_eq!(run(&mwf, &[7, 9, 11], &[], 13), (3, 3));
        // Monday 14 is today and not done yet.
        assert_eq!(run(&mwf, &[7, 9, 11], &[], 14), (3, 3));
        // Wednesday 9 missed.
        assert_eq!(run(&mwf, &[7, 11], &[], 13), (1, 1));
        let st = stats(&mwf, 1, None, &ticks(&[7], &[]), d(8));
        assert!(!st.today.due);
        let st = stats(&mwf, 1, None, &ticks(&[7], &[]), d(9));
        assert!(st.today.due);
    }

    #[test]
    fn weekly_streaks() {
        let three = Schedule::PerWeek(3);
        // Week of 7th: 3 done. Week of 14th: 3 done. Today 23rd (week of
        // 21st, under way, 1 done): still 2.
        let wk = [7, 8, 9, 14, 16, 18, 21];
        let st = stats(&three, 1, None, &ticks(&wk, &[]), d(23));
        assert_eq!(
            (st.unit, st.current, st.best, st.week_done),
            ("week", 2, 2, 1)
        );
        assert!(st.today.due);
        // Week of 14th short (2 done): broken.
        let st = stats(&three, 1, None, &ticks(&[7, 8, 9, 14, 16], &[]), d(23));
        assert_eq!((st.current, st.best), (0, 1));
        // ...unless a skip made up the shortfall.
        let st = stats(&three, 1, None, &ticks(&[7, 8, 9, 14, 16], &[17]), d(23));
        assert_eq!((st.current, st.best), (1, 1));
        // Done for the week: not due, unless already ticked today.
        let st = stats(&three, 1, None, &ticks(&[21, 22, 23], &[]), d(24));
        assert!(!st.today.due);
        let st = stats(&three, 1, None, &ticks(&[21, 22, 23], &[]), d(23));
        assert!(st.today.due && st.today.done);
    }

    #[test]
    fn targets_counts_and_start() {
        let mut days = BTreeMap::new();
        days.insert(
            d(7),
            Day {
                count: 8,
                skipped: false,
            },
        );
        days.insert(
            d(8),
            Day {
                count: 5,
                skipped: false,
            },
        );
        days.insert(
            d(9),
            Day {
                count: 8,
                skipped: false,
            },
        );
        let st = stats(&Schedule::EveryDay, 8, None, &days, d(9));
        assert_eq!((st.current, st.best), (1, 1));
        assert_eq!(st.today.count, 8);
        assert!(st.today.done);
        // Starting before the first tick counts the empty days as missed.
        let st = stats(&Schedule::EveryDay, 8, Some(d(5)), &days, d(9));
        assert_eq!(st.rate, Some(2.0 / 5.0));
        // Ticks after today don't count yet.
        let st = stats(&Schedule::EveryDay, 8, None, &days, d(6));
        assert_eq!((st.current, st.best, st.rate), (0, 0, None));
    }

    #[test]
    fn rate_leaves_out_passed_days() {
        // 7, 8 done; 9 skipped; 10 missed; 11 today, open.
        let st = stats(&Schedule::EveryDay, 1, None, &ticks(&[7, 8], &[9]), d(11));
        assert_eq!(st.rate, Some(2.0 / 3.0));
    }

    #[test]
    fn parses_schedules() {
        use serde_json::json;
        assert_eq!(
            Schedule::parse(&json!({"every": "day"})),
            Some(Schedule::EveryDay)
        );
        assert_eq!(
            Schedule::parse(&json!({"days": [5, 1]})),
            Some(Schedule::Days(vec![1, 5]))
        );
        assert_eq!(
            Schedule::parse(&json!({"per_week": 2})),
            Some(Schedule::PerWeek(2))
        );
        assert_eq!(Schedule::parse(&json!({"days": []})), None);
        assert_eq!(week_start(d(13)), d(7));
        assert_eq!(week_start(d(7)), d(7));
    }
}
