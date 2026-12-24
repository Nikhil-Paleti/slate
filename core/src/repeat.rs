//! How a task repeats: every week on set weekdays, every month on a day, or
//! every year on a date. The web app works its dates out the same way
//! (web/src/lib/repeat.ts), and fixtures/parsers.json tests both.

use jiff::civil::Date;
use serde_json::{Value, json};

use crate::dates::add;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rule {
    /// Weekdays, Monday = 1 ... Sunday = 7, in order, at least one.
    Week(Vec<i8>),
    /// A day of the month. One a month doesn't have is its last day.
    Month(i8),
    /// A month and its day. Feb 29 is Feb 28 in most years.
    Year(i8, i8),
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const DAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

/// This day of that month, or the month's last when it has no such day.
fn day_in(year: i16, month: i8, day: i8) -> Option<Date> {
    let first = Date::new(year, month, 1).ok()?;
    Date::new(year, month, day.min(first.days_in_month())).ok()
}

impl Rule {
    /// Reads `{"every":"week","days":[2]}`, `{"every":"month","day":31}` or
    /// `{"every":"year","month":4,"day":15}`.
    pub fn from_json(value: &Value) -> Option<Rule> {
        let given = value.as_object()?;
        let number = |key: &str, most: i64| {
            let n = given.get(key)?.as_i64()?;
            (1..=most).contains(&n).then_some(n as i8)
        };
        let (rule, fields) = match given.get("every")?.as_str()? {
            "week" => {
                let mut days = Vec::new();
                for d in given.get("days")?.as_array()? {
                    let d = d.as_i64().filter(|d| (1..=7).contains(d))? as i8;
                    if !days.contains(&d) {
                        days.push(d);
                    }
                }
                days.sort_unstable();
                (Rule::Week(days), 2)
            }
            "month" => (Rule::Month(number("day", 31)?), 2),
            "year" => (Rule::Year(number("month", 12)?, number("day", 31)?), 3),
            _ => return None,
        };
        let real = match &rule {
            Rule::Week(days) => !days.is_empty(),
            Rule::Month(_) => true,
            // 2024 has a Feb 29.
            Rule::Year(m, d) => Date::new(2024, *m, *d).is_ok(),
        };
        (real && given.len() == fields).then_some(rule)
    }

    /// The one form slate stores a rule in.
    pub fn to_json(&self) -> Value {
        match self {
            Rule::Week(days) => json!({ "every": "week", "days": days }),
            Rule::Month(day) => json!({ "every": "month", "day": day }),
            Rule::Year(month, day) => json!({ "every": "year", "month": month, "day": day }),
        }
    }

    /// Its first date after `after`, or None off the end of the calendar.
    pub fn next(&self, after: Date) -> Option<Date> {
        match self {
            Rule::Week(days) => (1..=7)
                .map(|n| add(after, n))
                .find(|d| *d > after && days.contains(&d.weekday().to_monday_one_offset())),
            Rule::Month(day) => {
                let next = after
                    .first_of_month()
                    .checked_add(jiff::Span::new().months(1))
                    .ok();
                [Some(after), next]
                    .into_iter()
                    .flatten()
                    .filter_map(|m| day_in(m.year(), m.month(), *day))
                    .find(|d| *d > after)
            }
            Rule::Year(month, day) => [after.year(), after.year().saturating_add(1)]
                .into_iter()
                .filter_map(|y| day_in(y, *month, *day))
                .find(|d| *d > after),
        }
    }

    /// Its first date on `day` or after it.
    pub fn from(&self, day: Date) -> Option<Date> {
        self.next(add(day, -1))
    }
}

/// How often some words say, before the task's day settles the rest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Often {
    /// Weekdays, Monday = 1 ... Sunday = 7, in order.
    Days(Vec<i8>),
    Week,
    Month,
    Year,
}

impl Often {
    /// The rule for a task on `day`: its weekday, its day of the month or its
    /// date.
    pub fn rule(self, day: Date) -> Rule {
        match self {
            Often::Days(days) => Rule::Week(days),
            Often::Week => Rule::Week(vec![day.weekday().to_monday_one_offset()]),
            Often::Month => Rule::Month(day.day()),
            Often::Year => Rule::Year(day.month(), day.day()),
        }
    }
}

/// Reads how often from the start of a line, and how many words that took:
/// every tue, every mon and wed, every day, weekday, week, month or year, or
/// daily, weekly, monthly, yearly.
pub fn read(words: &[&str]) -> Option<(Often, usize)> {
    let word = |k: usize| {
        let w = words.get(k)?.to_ascii_lowercase();
        Some(w.strip_suffix(',').unwrap_or(&w).to_owned())
    };
    let often = |w: &str| {
        Some(match w {
            "day" | "daily" => Often::Days((1..=7).collect()),
            "weekday" | "weekdays" => Often::Days((1..=5).collect()),
            "week" | "weekly" => Often::Week,
            "month" | "monthly" => Often::Month,
            "year" | "yearly" => Often::Year,
            _ => return None,
        })
    };
    let first = word(0)?;
    if first == "daily" || matches!(&*first, "weekly" | "monthly" | "yearly") {
        return Some((often(&first)?, 1));
    }
    if first != "every" {
        return None;
    }
    let second = word(1)?;
    if let Some(o) = often(&second).filter(|_| !second.ends_with("ly")) {
        return Some((o, 2));
    }
    let day = |k: usize| crate::dates::weekday(&word(k)?).map(|d| if d == 0 { 7 } else { d as i8 });
    let (mut days, mut k) = (Vec::new(), 1);
    loop {
        if let Some(d) = day(k) {
            if !days.contains(&d) {
                days.push(d);
            }
        } else if days.is_empty() || word(k).as_deref() != Some("and") || day(k + 1).is_none() {
            break;
        }
        k += 1;
    }
    days.sort_unstable();
    (!days.is_empty()).then_some((Often::Days(days), k))
}

/// "every Tuesday", "every Mon, Wed and Fri", "every month on the 1st",
/// "every year on Apr 15".
impl std::fmt::Display for Rule {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let day = |d: &i8| DAYS[usize::from(d.unsigned_abs() - 1)];
        match self {
            Rule::Week(days) => match days.as_slice() {
                [1, 2, 3, 4, 5, 6, 7] => f.write_str("every day"),
                [1, 2, 3, 4, 5] => f.write_str("every weekday"),
                [one] => write!(f, "every {}", day(one)),
                [first @ .., last] => {
                    let first: Vec<&str> = first.iter().map(|d| &day(d)[..3]).collect();
                    write!(f, "every {} and {}", first.join(", "), &day(last)[..3])
                }
                [] => Ok(()),
            },
            Rule::Month(day) => {
                let th = match (day % 10, day) {
                    (_, 11..=13) => "th",
                    (1, _) => "st",
                    (2, _) => "nd",
                    (3, _) => "rd",
                    _ => "th",
                };
                write!(f, "every month on the {day}{th}")
            }
            Rule::Year(month, day) => {
                let month = MONTHS[usize::from(month.unsigned_abs() - 1)];
                write!(f, "every year on {month} {day}")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_has_one_form() {
        let read = |v: Value| Rule::from_json(&v).map(|r| r.to_json());
        assert_eq!(
            read(json!({"days": [5, 2, 2], "every": "week"})),
            Some(json!({"every": "week", "days": [2, 5]}))
        );
        for good in [
            json!({"every": "month", "day": 31}),
            json!({"every": "year", "month": 2, "day": 29}),
        ] {
            assert_eq!(read(good.clone()), Some(good));
        }
        for bad in [
            json!(null),
            json!("week"),
            json!({"every": "day"}),
            json!({"every": "week"}),
            json!({"every": "week", "days": []}),
            json!({"every": "week", "days": [0]}),
            json!({"every": "week", "days": [1], "day": 1}),
            json!({"every": "month", "day": 32}),
            json!({"every": "month", "day": 1.5}),
            json!({"every": "year", "month": 2, "day": 30}),
            json!({"every": "year", "day": 3}),
        ] {
            assert_eq!(read(bad.clone()), None, "{bad}");
        }
    }

    #[test]
    fn the_calendar_ends() {
        let last = jiff::civil::date(9999, 12, 31);
        for rule in [Rule::Week(vec![1]), Rule::Month(1), Rule::Year(1, 1)] {
            assert_eq!(rule.next(last), None, "{rule}");
        }
    }
}
