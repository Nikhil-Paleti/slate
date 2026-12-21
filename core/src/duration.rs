//! Lengths as people type them: 90m, 1h30, 1h30m, 1.5h, 1:30, 45 (minutes),
//! 2 hours, 1h 30m, or, once a space's day length is set, 1d, 0.5d or 1d4h.
//!
//! slate keeps lengths in whole minutes. Nothing here assumes how long a
//! day is: `1d` only means something once a day length is given.

/// The longest length slate takes, in minutes: a month of days.
pub const MAX_MINUTES: i64 = 60 * 24 * 31;

/// Why a length couldn't be read. Each caller words its own message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// Not a length at all.
    Unreadable,
    /// It counts days, and no day length was given.
    NeedsDay,
    /// Under a minute or over [`MAX_MINUTES`].
    OutOfRange,
}

/// Minutes in `text`. `day` is the day length in minutes, if set.
pub fn minutes(text: &str, day: Option<i64>) -> Result<i64, Error> {
    let m = exact(text, day)?.round();
    if !(1.0..=MAX_MINUTES as f64).contains(&m) {
        return Err(Error::OutOfRange);
    }
    Ok(m as i64)
}

/// Minutes in `text` as written, not rounded or range-checked: 0.5m is
/// half a minute. For time entries, which keep milliseconds.
pub fn exact(text: &str, day: Option<i64>) -> Result<f64, Error> {
    let t = text.trim().to_ascii_lowercase().replace(' ', "");
    if t.is_empty() {
        return Err(Error::Unreadable);
    }
    let total: f64 = if let Some((h, m)) = t.split_once(':') {
        let h: u32 = h.parse().map_err(|_| Error::Unreadable)?;
        let m: u32 = m
            .parse()
            .ok()
            .filter(|m| *m < 60)
            .ok_or(Error::Unreadable)?;
        f64::from(h) * 60.0 + f64::from(m)
    } else if let Ok(m) = t.parse::<f64>() {
        m
    } else {
        let mut total = 0.0;
        let mut num = String::new();
        let mut last_hours = false;
        let mut chars = t.chars().peekable();
        while let Some(c) = chars.next() {
            if c.is_ascii_digit() || c == '.' {
                num.push(c);
                continue;
            }
            let mut unit = String::from(c);
            while let Some(&n) = chars.peek().filter(|n| n.is_ascii_alphabetic()) {
                unit.push(n);
                chars.next();
            }
            let n: f64 = num.parse().map_err(|_| Error::Unreadable)?;
            num.clear();
            last_hours = false;
            total += match unit.as_str() {
                "d" | "day" | "days" => match day {
                    Some(d) => n * d as f64,
                    None => return Err(Error::NeedsDay),
                },
                "h" | "hr" | "hrs" | "hour" | "hours" => {
                    last_hours = true;
                    n * 60.0
                }
                "m" | "min" | "mins" | "minute" | "minutes" => n,
                _ => return Err(Error::Unreadable),
            };
        }
        // 1h30 means 1h30m.
        if !num.is_empty() {
            if !last_hours {
                return Err(Error::Unreadable);
            }
            total += num.parse::<f64>().map_err(|_| Error::Unreadable)?;
        }
        total
    };
    if !total.is_finite() {
        return Err(Error::Unreadable);
    }
    Ok(total)
}

/// Whether `text` counts days, so reading it needs the day length.
pub fn needs_day(text: &str) -> bool {
    minutes(text, None) == Err(Error::NeedsDay)
}

/// A length as people say it: 45m, 2h, 1h30.
pub fn show(minutes: i64) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m}m"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h{m:02}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_lengths() {
        for (text, want) in [
            ("90m", 90),
            ("90", 90),
            ("45", 45),
            ("1h", 60),
            ("2h", 120),
            ("1h30", 90),
            ("1h30m", 90),
            ("1h 30m", 90),
            ("1.5h", 90),
            ("1:30", 90),
            ("15 min", 15),
            ("20 min", 20),
            ("2 hours", 120),
            ("3 hours", 180),
            ("1hour30minutes", 90),
        ] {
            assert_eq!(minutes(text, None), Ok(want), "{text}");
        }
    }

    #[test]
    fn days_need_a_day_length() {
        assert_eq!(minutes("1d", None), Err(Error::NeedsDay));
        assert!(needs_day("1d4h"));
        assert!(needs_day("1.5 days"));
        assert!(!needs_day("2h"));
        assert!(!needs_day("soon"));
        assert_eq!(minutes("1d", Some(480)), Ok(480));
        assert_eq!(minutes("2d", Some(480)), Ok(960));
        assert_eq!(minutes("1d2h", Some(360)), Ok(480));
        assert_eq!(minutes("0.5d", Some(480)), Ok(240));
        assert_eq!(minutes("1.5 days", Some(480)), Ok(720));
        assert_eq!(minutes("xd", Some(480)), Err(Error::Unreadable));
    }

    #[test]
    fn refuses_nonsense() {
        for text in [
            "", "abc", "soon", "1x", "1:75", "30m15", "1h-5", "-5m", "nan", "inf",
        ] {
            assert_eq!(minutes(text, None), Err(Error::Unreadable), "{text}");
        }
        for text in ["0", "0m", "-5", "1000h", "2000h"] {
            assert_eq!(minutes(text, None), Err(Error::OutOfRange), "{text}");
        }
    }

    #[test]
    fn exact_lengths() {
        assert_eq!(exact("0.5m", None), Ok(0.5));
        assert_eq!(exact("1h30", None), Ok(90.0));
        assert_eq!(exact("0", None), Ok(0.0));
        assert_eq!(exact("x", None), Err(Error::Unreadable));
    }

    #[test]
    fn shows_lengths() {
        assert_eq!(show(45), "45m");
        assert_eq!(show(120), "2h");
        assert_eq!(show(90), "1h30");
        assert_eq!(show(65), "1h05");
    }
}
