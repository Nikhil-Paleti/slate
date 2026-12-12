//! Reads how long something takes, as people type it: 90m, 1h30, 1h30m,
//! 1.5h, 1:30, 45 (minutes) or, once a space's day length is set, 1d.
//!
//! slate stores lengths in whole minutes. Nothing here assumes how long a
//! day is: `1d` only means something once he has said how long his day is.

/// Minutes in `text`. `day` is the space's day length in minutes, if set.
pub fn minutes(text: &str, day: Option<i64>) -> Result<i64, String> {
    let t = text.trim().to_ascii_lowercase().replace(' ', "");
    let bad = || format!("can't read the length {text:?}; try 90m, 1h, 1h30 or 1.5h");
    if t.is_empty() {
        return Err(bad());
    }
    let total: f64 = if let Some((h, m)) = t.split_once(':') {
        let h: u32 = h.parse().map_err(|_| bad())?;
        let m: u32 = m.parse().ok().filter(|m| *m < 60).ok_or_else(bad)?;
        f64::from(h * 60 + m)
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
            let n: f64 = num.parse().map_err(|_| bad())?;
            num.clear();
            last_hours = false;
            total += match unit.as_str() {
                "d" | "day" | "days" => match day {
                    Some(d) => n * d as f64,
                    None => {
                        return Err("this space has no day length yet, so give hours, like 8h \
                             (or set it with set_budget's day)"
                            .into());
                    }
                },
                "h" | "hr" | "hrs" | "hour" | "hours" => {
                    last_hours = true;
                    n * 60.0
                }
                "m" | "min" | "mins" | "minute" | "minutes" => n,
                _ => return Err(bad()),
            };
        }
        // 1h30 means 1h30m.
        if !num.is_empty() {
            if !last_hours {
                return Err(bad());
            }
            total += num.parse::<f64>().map_err(|_| bad())?;
        }
        total
    };
    let m = total.round() as i64;
    if !(1..=crate::model::MAX_ESTIMATE).contains(&m) {
        return Err(format!(
            "{text:?} is out of range; give from 1m to {}h",
            crate::model::MAX_ESTIMATE / 60
        ));
    }
    Ok(m)
}

/// Minutes from a JSON value: a whole number of minutes or text like 1h30.
pub fn from_json(v: &serde_json::Value, day: Option<i64>) -> Result<i64, String> {
    match v {
        serde_json::Value::Number(n) => n
            .as_i64()
            .filter(|m| (1..=crate::model::MAX_ESTIMATE).contains(m))
            .ok_or_else(|| "a length in minutes must be a whole number of at least 1".into()),
        serde_json::Value::String(s) => minutes(s, day),
        _ => Err("give a length as minutes (90) or text (1h30)".into()),
    }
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
            ("1h", 60),
            ("1h30", 90),
            ("1h30m", 90),
            ("1h 30m", 90),
            ("1.5h", 90),
            ("1:30", 90),
            ("15 min", 15),
            ("2 hours", 120),
        ] {
            assert_eq!(minutes(text, None), Ok(want), "{text}");
        }
    }

    #[test]
    fn days_need_a_day_length() {
        assert!(
            minutes("1d", None)
                .unwrap_err()
                .contains("no day length yet")
        );
        assert_eq!(minutes("1d", Some(480)), Ok(480));
        assert_eq!(minutes("1d2h", Some(360)), Ok(480));
        assert_eq!(minutes("0.5d", Some(480)), Ok(240));
    }

    #[test]
    fn refuses_nonsense() {
        for text in ["", "abc", "1x", "0", "0m", "1:75", "30m15", "-5m"] {
            assert!(minutes(text, None).is_err(), "{text}");
        }
        assert!(minutes("1000h", None).is_err());
    }

    #[test]
    fn json_lengths() {
        assert_eq!(from_json(&serde_json::json!(45), None), Ok(45));
        assert_eq!(from_json(&serde_json::json!("2h"), None), Ok(120));
        assert!(from_json(&serde_json::json!(0), None).is_err());
        assert!(from_json(&serde_json::json!(1.5), None).is_err());
        assert!(from_json(&serde_json::json!(true), None).is_err());
    }

    #[test]
    fn shows_lengths() {
        assert_eq!(show(45), "45m");
        assert_eq!(show(120), "2h");
        assert_eq!(show(90), "1h30");
        assert_eq!(show(65), "1h05");
    }
}
