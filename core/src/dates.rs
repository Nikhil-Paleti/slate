//! Days as people type them, read the way the web app's quick-add reads
//! them: today, tomorrow (tod, tmr, tmrw), a weekday (mon, friday),
//! next fri, dec 11, 11 dec, 12/11, 2026-12-11. Which day is today is the
//! caller's to say.

use jiff::civil::Date;

const WEEKDAYS: [&str; 7] = [
    "sunday",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
];
const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

/// `d` moved by `days`, or `d` itself if that's off the calendar.
pub fn add(d: Date, days: i64) -> Date {
    d.checked_add(jiff::Span::new().days(days)).unwrap_or(d)
}

/// One day's even share of a task's minutes, from its first day to its last.
/// All of them for a task of one day, as with no `until` or one that isn't
/// after `on`. The web app shares them the same way (web/src/lib/plan.ts).
pub fn share(minutes: i64, on: Option<&str>, until: Option<&str>) -> i64 {
    let day = |d: Option<&str>| d.and_then(|d| d.parse::<Date>().ok());
    let days = match (day(on), day(until)) {
        (Some(on), Some(until)) if until > on => i64::from((until - on).get_days()) + 1,
        _ => 1,
    };
    (minutes * 2 + days) / (days * 2)
}

fn weekday_index(d: Date) -> i64 {
    d.weekday().to_sunday_zero_offset().into()
}

/// "Monday" for 1: a weekday's name, numbered from 0 for Sunday.
pub fn weekday_name(n: i64) -> Option<String> {
    let name = WEEKDAYS.get(usize::try_from(n).ok()?)?;
    Some(format!("{}{}", name[..1].to_ascii_uppercase(), &name[1..]))
}

/// 0 for Sunday; at least three letters of the name.
pub fn weekday(word: &str) -> Option<i64> {
    let w = word.to_ascii_lowercase();
    (w.len() >= 3)
        .then(|| WEEKDAYS.iter().position(|d| d.starts_with(&w)))
        .flatten()
        .map(|n| n as i64)
}

/// 1-12; at least three letters of the name, an optional dot.
fn month(word: &str) -> Option<i8> {
    let w = word.to_ascii_lowercase();
    let w = w.strip_suffix('.').unwrap_or(&w);
    (w.len() >= 3)
        .then(|| MONTHS.iter().position(|m| m.starts_with(w)))
        .flatten()
        .map(|n| n as i8 + 1)
}

/// A day of the month: 11, 11th.
fn day(word: &str) -> Option<i8> {
    let w = word.to_ascii_lowercase();
    let digits = ["st", "nd", "rd", "th"]
        .iter()
        .find_map(|s| w.strip_suffix(s))
        .unwrap_or(&w);
    (!digits.is_empty() && digits.len() <= 2 && digits.bytes().all(|b| b.is_ascii_digit()))
        .then(|| digits.parse().ok())
        .flatten()
}

/// The next date with this month and day: this year, or next if it's passed.
fn next_date(today: Date, m: i8, d: i8) -> Option<Date> {
    let this = Date::new(today.year(), m, d).ok()?;
    if this >= today {
        Some(this)
    } else {
        Date::new(today.year() + 1, m, d).ok()
    }
}

/// Reads a due date at the start of `words`; returns it and how many words
/// it took.
pub fn read(words: &[&str], today: Date) -> Option<(Date, usize)> {
    let w = words.first()?.to_ascii_lowercase();
    let next = words.get(1).copied();
    match w.as_str() {
        "today" | "tod" => return Some((today, 1)),
        "tomorrow" | "tmr" | "tmrw" => return Some((add(today, 1), 1)),
        "next" => {
            let wd = weekday(next?)?;
            let ahead = match (wd - weekday_index(today) + 7) % 7 {
                0 => 7,
                n => n,
            };
            return Some((add(today, ahead + 7), 2));
        }
        _ => {}
    }
    if let Some(wd) = weekday(&w) {
        return Some((add(today, (wd - weekday_index(today) + 7) % 7), 1));
    }
    if let Ok(d) = w.parse::<Date>() {
        // Only the exact YYYY-MM-DD form.
        return (w.len() == 10).then_some((d, 1));
    }
    if let Some((m, d)) = w.split_once('/') {
        let m: i8 = m.parse().ok().filter(|_| m.len() <= 2)?;
        let d: i8 = d.parse().ok().filter(|_| d.len() <= 2)?;
        return next_date(today, m, d).map(|d| (d, 1));
    }
    if let (Some(m), Some(d)) = (month(&w), next.and_then(day)) {
        return next_date(today, m, d).map(|d| (d, 2));
    }
    if let (Some(d), Some(m)) = (day(&w), next.and_then(month)) {
        return next_date(today, m, d).map(|d| (d, 2));
    }
    None
}

/// The last of several days in `text`: the first such day from `from` on, but
/// today and tomorrow are what they are.
pub fn last(text: &str, from: Date, today: Date) -> Option<Date> {
    let named = ["today", "tod", "tomorrow", "tmr", "tmrw"];
    let named = named.iter().any(|n| text.trim().eq_ignore_ascii_case(n));
    whole(text, if named { today } else { from })
}

/// Days in one word, joined by a dash: wed-fri, today-thu, 12/30-1/2. The
/// second is the first such day from the first one on.
fn range(word: &str, today: Date) -> Option<(Date, Date)> {
    let (a, b) = word.split_once(['-', '–'])?;
    let from = whole(a, today)?;
    let to = last(b, from, today)?;
    (to >= from).then_some((from, to))
}

/// Like [`read`], for a day or several (wed-fri): the first, the last if
/// there are several, and how many words it took.
pub fn read_days(words: &[&str], today: Date) -> Option<(Date, Option<Date>, usize)> {
    match range(words.first()?, today) {
        Some((from, to)) => Some((from, Some(to).filter(|to| *to > from), 1)),
        None => read(words, today).map(|(d, take)| (d, None, take)),
    }
}

/// The day in `text`, which must be a day and nothing more.
pub fn whole(text: &str, today: Date) -> Option<Date> {
    let words: Vec<&str> = text.split_whitespace().collect();
    match read(&words, today) {
        Some((d, take)) if take == words.len() => Some(d),
        _ => None,
    }
}

/// Why [`past`] gave no day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PastError {
    /// Not a day at all.
    Unreadable,
    /// A day that hasn't come yet.
    NotYet,
}

/// A day that has already come, for ticking a habit: today, yesterday,
/// a weekday (the last one), dec 3, 12/3 or 2026-12-03.
pub fn past(text: &str, today: Date) -> Result<Date, PastError> {
    let t = text.trim().to_ascii_lowercase();
    let words: Vec<&str> = t.split_whitespace().collect();
    let d = match words.as_slice() {
        ["yesterday" | "yest" | "yday"] => Some(add(today, -1)),
        [w] if weekday(w).is_some() => {
            let wd = weekday(w).unwrap_or_default();
            Some(add(today, -((weekday_index(today) - wd + 7) % 7)))
        }
        _ => match read(&words, today) {
            Some((d, take))
                if take == words.len()
                    && d > today
                    && (t.contains('/')
                        || (take == 2 && words.iter().any(|w| month(w).is_some()))) =>
            {
                // dec 3 and 12/3 mean the last one, not the next.
                Date::new(d.year() - 1, d.month(), d.day()).ok()
            }
            Some((d, take)) if take == words.len() => Some(d),
            _ => None,
        },
    };
    match d {
        Some(d) if d <= today => Ok(d),
        Some(_) => Err(PastError::NotYet),
        None => Err(PastError::Unreadable),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUN: Date = jiff::civil::date(2026, 12, 6);

    fn due(text: &str) -> Option<String> {
        let words: Vec<&str> = text.split_whitespace().collect();
        read(&words, SUN).map(|(d, _)| d.to_string())
    }

    #[test]
    fn reads_dates_like_the_web_app() {
        assert_eq!(due("today").as_deref(), Some("2026-12-06"));
        assert_eq!(due("tomorrow").as_deref(), Some("2026-12-07"));
        assert_eq!(due("sunday").as_deref(), Some("2026-12-06"));
        assert_eq!(due("fri").as_deref(), Some("2026-12-11"));
        assert_eq!(due("next mon").as_deref(), Some("2026-12-14"));
        assert_eq!(due("next sun").as_deref(), Some("2026-12-20"));
        assert_eq!(due("dec 24").as_deref(), Some("2026-12-24"));
        assert_eq!(due("Dec. 24th").as_deref(), Some("2026-12-24"));
        assert_eq!(due("3 jan").as_deref(), Some("2027-01-03"));
        assert_eq!(due("1/15").as_deref(), Some("2027-01-15"));
        assert_eq!(due("2027-02-01").as_deref(), Some("2027-02-01"));
        assert_eq!(due("2027-02-31"), None);
        assert_eq!(due("2/30"), None);
        assert_eq!(due("fr"), None);
        assert_eq!(due("notes"), None);
        assert_eq!(due("next week"), None);
    }

    #[test]
    fn days_share_a_length() {
        let over = |minutes, until| share(minutes, Some("2026-12-23"), until);
        assert_eq!(over(360, Some("2026-12-25")), 120);
        assert_eq!(over(100, Some("2026-12-25")), 33);
        assert_eq!(over(45, Some("2026-12-24")), 23, "to the nearest minute");
        for one in [None, Some("2026-12-23"), Some("2026-12-01")] {
            assert_eq!(over(360, one), 360, "{one:?}");
        }
        assert_eq!(share(360, None, Some("2026-12-25")), 360);
    }

    #[test]
    fn whole_text_only() {
        assert_eq!(whole("next fri", SUN).unwrap().to_string(), "2026-12-18");
        assert_eq!(whole("fri please", SUN), None);
        assert_eq!(whole("soon", SUN), None);
    }

    #[test]
    fn past_days_for_habits() {
        let p = |s: &str| past(s, SUN).map(|d| d.to_string());
        assert_eq!(p("today").as_deref(), Ok("2026-12-06"));
        assert_eq!(p("yesterday").as_deref(), Ok("2026-12-05"));
        assert_eq!(p("sun").as_deref(), Ok("2026-12-06"));
        assert_eq!(p("fri").as_deref(), Ok("2026-12-04"));
        assert_eq!(p("Monday").as_deref(), Ok("2026-11-30"));
        assert_eq!(p("dec 3").as_deref(), Ok("2026-12-03"));
        assert_eq!(p("12/24").as_deref(), Ok("2025-12-24"));
        assert_eq!(p("24 dec").as_deref(), Ok("2025-12-24"));
        assert_eq!(p("2026-11-01").as_deref(), Ok("2026-11-01"));
        assert_eq!(p("tomorrow"), Err(PastError::NotYet));
        assert_eq!(p("2027-01-01"), Err(PastError::NotYet));
        assert_eq!(p("someday"), Err(PastError::Unreadable));
    }
}
