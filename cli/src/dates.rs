//! Due dates, read the way the web app's quick-add reads them, and shown
//! the short way ("today", "Fri", "Dec 24"). Days are on this computer's
//! calendar.
//!
//!   today, tomorrow (tod, tmr, tmrw), a weekday (mon, friday),
//!   next fri, dec 11, 11 dec, 12/11, 2026-12-11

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

/// Today on this computer's calendar.
pub fn today() -> Date {
    jiff::ZonedDateTime::now().date()
}

pub fn add(d: Date, days: i64) -> Date {
    d.checked_add(jiff::Span::new().days(days)).unwrap_or(d)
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

/// What a `--due` flag means: a date, or `None` for "none" / "clear".
pub fn flag(text: &str, today: Date) -> Result<Option<Date>, String> {
    let t = text.trim();
    if ["none", "clear", "no", "-"]
        .iter()
        .any(|n| t.eq_ignore_ascii_case(n))
    {
        return Ok(None);
    }
    let words: Vec<&str> = t.split_whitespace().collect();
    match read(&words, today) {
        Some((d, take)) if take == words.len() => Ok(Some(d)),
        _ => Err(format!(
            "can't read the date {text:?}; try today, fri, next mon, dec 24, 12/24 or 2026-12-24"
        )),
    }
}

/// A habit's day: like the server, a day runs until 4 AM, so a tick at
/// 1 AM still counts for the evening before.
/// A time of day as the server takes it, 24-hour HH:MM, from 10:00,
/// 9:30, 10am, 3pm or 9:30pm.
pub fn clock(text: &str) -> Option<String> {
    let t = text.trim().to_ascii_lowercase();
    let (body, half) = if let Some(b) = t.strip_suffix("am") {
        (b.trim(), Some(false))
    } else if let Some(b) = t.strip_suffix("pm") {
        (b.trim(), Some(true))
    } else {
        (t.as_str(), None)
    };
    let (h, m) = match body.split_once(':') {
        Some((h, m)) if m.len() == 2 => (h, m),
        Some(_) => return None,
        None if half.is_some() => (body, "00"),
        None => return None,
    };
    if h.is_empty() || h.len() > 2 || !h.bytes().chain(m.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (mut h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    if m > 59 {
        return None;
    }
    match half {
        Some(pm) if (1..=12).contains(&h) => h = h % 12 + if pm { 12 } else { 0 },
        Some(_) => return None,
        None if h > 23 => return None,
        None => {}
    }
    Some(format!("{h:02}:{m:02}"))
}

/// A `--at` value: a time of day, or `none` to clear it.
pub fn at_flag(text: &str) -> Result<Option<String>, String> {
    if text.eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    clock(text)
        .map(Some)
        .ok_or_else(|| format!("{text:?} isn't a time; try 10:00, 9:30 or 3pm"))
}

pub fn habit_today() -> Date {
    let now = jiff::ZonedDateTime::now();
    now.checked_sub(jiff::Span::new().hours(4))
        .map(|z| z.date())
        .unwrap_or_else(|_| now.date())
}

/// A day that has already come, for ticking a habit: today, yesterday,
/// a weekday (the last one), dec 3, 12/3 or 2026-12-03.
pub fn past(text: &str, today: Date) -> Result<Date, String> {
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
        Some(_) => Err(format!("{text:?} hasn't come yet")),
        None => Err(format!(
            "can't read the day {text:?}; try today, yesterday, mon, dec 3 or 2026-12-03"
        )),
    }
}

/// How close a due date is, for colouring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    Overdue,
    Soon,
    Later,
}

/// "today", "tomorrow", "Fri" (within a week), "Dec 24", or "Jan 3 2028"
/// outside this year.
pub fn short(due: Date, today: Date) -> (String, When) {
    let days = i64::from((due - today).get_days());
    let when = match days {
        ..0 => When::Overdue,
        0..=2 => When::Soon,
        _ => When::Later,
    };
    let text = match days {
        -1 => "yesterday".into(),
        0 => "today".into(),
        1 => "tomorrow".into(),
        2..=6 => due.strftime("%a").to_string(),
        _ if due.year() == today.year() => due.strftime("%b %-d").to_string(),
        _ => due.strftime("%b %-d %Y").to_string(),
    };
    (text, when)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUN: Date = jiff::civil::date(2026, 12, 6);

    #[test]
    fn times_of_day() {
        for (text, want) in [
            ("10:00", "10:00"),
            ("9:30", "09:30"),
            ("10am", "10:00"),
            ("12am", "00:00"),
            ("12pm", "12:00"),
            ("3pm", "15:00"),
            ("9:30 PM", "21:30"),
            ("23:59", "23:59"),
        ] {
            assert_eq!(clock(text).as_deref(), Some(want), "{text}");
        }
        for bad in ["24:00", "13pm", "0am", "9:5", "9", "noon", "", "10:60"] {
            assert_eq!(clock(bad), None, "{bad}");
        }
        assert_eq!(at_flag("none"), Ok(None));
        assert!(at_flag("later").is_err());
    }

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
    fn flags_take_the_whole_text() {
        assert_eq!(
            flag("next fri", SUN).unwrap().unwrap().to_string(),
            "2026-12-18"
        );
        assert_eq!(flag("none", SUN).unwrap(), None);
        assert!(flag("fri please", SUN).is_err());
        assert!(flag("soon", SUN).is_err());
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
        assert!(p("tomorrow").is_err());
        assert!(p("2027-01-01").is_err());
        assert!(p("someday").is_err());
    }

    #[test]
    fn short_names() {
        let d = |s: &str| s.parse::<Date>().unwrap();
        assert_eq!(
            short(d("2026-12-05"), SUN),
            ("yesterday".into(), When::Overdue)
        );
        assert_eq!(
            short(d("2026-11-30"), SUN),
            ("Nov 30".into(), When::Overdue)
        );
        assert_eq!(short(d("2026-12-06"), SUN), ("today".into(), When::Soon));
        assert_eq!(short(d("2026-12-07"), SUN), ("tomorrow".into(), When::Soon));
        assert_eq!(short(d("2026-12-11"), SUN), ("Fri".into(), When::Later));
        assert_eq!(short(d("2026-12-24"), SUN), ("Dec 24".into(), When::Later));
        assert_eq!(
            short(d("2027-01-03"), SUN),
            ("Jan 3 2027".into(), When::Later)
        );
    }
}
