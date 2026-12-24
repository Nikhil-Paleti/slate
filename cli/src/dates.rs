//! Due dates, read the way the web app's quick-add reads them, and shown
//! the short way ("today", "Fri", "Dec 24"). Days are on this computer's
//! calendar. The reading is slate_core's (core/src/dates.rs).
//!
//!   today, tomorrow (tod, tmr, tmrw), a weekday (mon, friday),
//!   next fri, dec 11, 11 dec, 12/11, 2026-12-11

use jiff::civil::Date;

pub use slate_core::dates::{add, read, read_days, weekday, weekday_name};

/// Today on this computer's calendar.
pub fn today() -> Date {
    jiff::ZonedDateTime::now().date()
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
    slate_core::dates::whole(t, today).map(Some).ok_or_else(|| {
        format!(
            "can't read the date {text:?}; try today, fri, next mon, dec 24, 12/24 or 2026-12-24"
        )
    })
}

/// What an `--until` flag means, beside the first day: the last one, or
/// `None` for "none" / "clear". A weekday is the first one after that.
pub fn until_flag(text: &str, from: Option<Date>, today: Date) -> Result<Option<Date>, String> {
    if flag(text, today)?.is_none() {
        return Ok(None);
    }
    let from =
        from.ok_or("--until is the last of several days; give the first too, like --on wed")?;
    match slate_core::dates::last(text.trim(), from, today) {
        Some(day) if day >= from => Ok(Some(day)),
        _ => Err(format!("the last day, {text:?}, is before the first")),
    }
}

/// A time of day as the server takes it, 24-hour HH:MM, from 10:00,
/// 9:30, 10am, 3pm or 9:30pm (slate_core, shared with the server).
pub fn clock(text: &str) -> Option<String> {
    slate_core::clock::hhmm(text)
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

/// What a `--repeat` flag means, for a task on `day`: a rule as the server
/// takes it, or null for "never".
pub fn repeat_flag(text: &str, day: Date) -> Result<serde_json::Value, String> {
    let text = text.trim();
    let clear = ["never", "none", "clear", "no", "-"];
    if clear.iter().any(|n| text.eq_ignore_ascii_case(n)) {
        return Ok(serde_json::Value::Null);
    }
    // "tue" and "month" do too.
    let mut words: Vec<&str> = text.split_whitespace().collect();
    if slate_core::repeat::read(&words).is_none() {
        words.insert(0, "every");
    }
    match slate_core::repeat::read(&words) {
        Some((often, take)) if take == words.len() => Ok(often.rule(day).to_json()),
        _ => Err(format!(
            "can't read the repeat {text:?}; try every tue, every mon and wed, every weekday, every month, every year or never"
        )),
    }
}

/// A habit's day: like the server, a day runs until 4 AM, so a tick at
/// 1 AM still counts for the evening before.
pub fn habit_today() -> Date {
    let now = jiff::ZonedDateTime::now();
    now.checked_sub(jiff::Span::new().hours(4))
        .map(|z| z.date())
        .unwrap_or_else(|_| now.date())
}

/// A day that has already come, for ticking a habit: today, yesterday,
/// a weekday (the last one), dec 3, 12/3 or 2026-12-03.
pub fn past(text: &str, today: Date) -> Result<Date, String> {
    use slate_core::dates::PastError;
    slate_core::dates::past(text, today).map_err(|e| match e {
        PastError::NotYet => format!("{text:?} hasn't come yet"),
        PastError::Unreadable => {
            format!("can't read the day {text:?}; try today, yesterday, mon, dec 3 or 2026-12-03")
        }
    })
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
    fn repeats() {
        for text in ["every tue", "tue", "Tuesday"] {
            let rule = serde_json::json!({"every": "week", "days": [2]});
            assert_eq!(repeat_flag(text, SUN), Ok(rule), "{text}");
        }
        let monthly = serde_json::json!({"every": "month", "day": 6});
        assert_eq!(repeat_flag("month", SUN), Ok(monthly.clone()));
        assert_eq!(repeat_flag("monthly", SUN), Ok(monthly));
        assert_eq!(repeat_flag("never", SUN), Ok(serde_json::Value::Null));
        for text in ["", "every", "every tue or so", "3x a week"] {
            assert!(repeat_flag(text, SUN).is_err(), "{text}");
        }
    }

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
    fn the_last_day_comes_after_the_first() {
        let wed = jiff::civil::date(2026, 12, 16);
        let until = |s: &str| until_flag(s, Some(wed), SUN).map(|d| d.map(|d| d.to_string()));
        assert_eq!(until("fri"), Ok(Some("2026-12-18".into())));
        assert_eq!(until("dec 20"), Ok(Some("2026-12-20".into())));
        assert_eq!(until("none"), Ok(None));
        assert!(until("tomorrow").unwrap_err().contains("before the first"));
        assert!(until("soon").unwrap_err().starts_with("can't read"));
        assert!(until_flag("fri", None, SUN).unwrap_err().contains("--on"));
    }

    #[test]
    fn past_days_say_why_not() {
        assert_eq!(past("yesterday", SUN).unwrap().to_string(), "2026-12-05");
        assert_eq!(
            past("tomorrow", SUN).unwrap_err(),
            "\"tomorrow\" hasn't come yet"
        );
        assert!(
            past("someday", SUN)
                .unwrap_err()
                .starts_with("can't read the day")
        );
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
