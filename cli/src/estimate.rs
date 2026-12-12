//! Estimates: how long a task should take, typed like 45m, 2h, 1h30 or
//! 1.5h, or 2d once the space's day length is set. slate keeps them in
//! whole minutes.

use serde_json::{Value, json};

use crate::Ctx;
use crate::out::Fail;

/// The longest estimate the server takes, in minutes: a month of days.
const MAX: i64 = 60 * 24 * 31;

/// Whether an estimate is given in days, which needs the space's day.
pub fn uses_days(text: &str) -> bool {
    let t = text.trim().to_ascii_lowercase();
    t.ends_with('d') || t.contains("day")
}

/// A space's day length in minutes, if he set it; only looked up when an
/// estimate is in days.
pub fn day_of(ctx: &Ctx, space_id: &str, text: &str) -> Result<Option<i64>, Fail> {
    if !uses_days(text) || space_id.is_empty() {
        return Ok(None);
    }
    Ok(ctx.api.get(&format!("/api/spaces/{space_id}"))?["day_min"].as_i64())
}

/// Minutes in an estimate: 45m, 2h, 1h30, 1h30m, 1.5h, 1:30 or 90, or a
/// number of days when `day` (the space's day, in minutes) is known.
pub fn minutes(text: &str, day: Option<i64>) -> Result<i64, Fail> {
    let t = text.trim().to_ascii_lowercase().replace(' ', "");
    let bad = || {
        Fail::new(format!(
            "can't read the estimate {text:?}; try 45m, 2h, 1h30 or 1.5h"
        ))
    };
    let total: f64 = if uses_days(&t) {
        let Some(day) = day else {
            return Err(Fail::new(
                "this space has no day length yet, so give hours, like 8h \
                 (or set it: slate hours SPACE --day 8h)",
            ));
        };
        let n = t
            .trim_end_matches("days")
            .trim_end_matches("day")
            .trim_end_matches('d');
        let n: f64 = n.parse().map_err(|_| bad())?;
        n * day as f64
    } else if let Some((h, m)) = t.split_once(':') {
        let h: u32 = h.parse().map_err(|_| bad())?;
        let m: u32 = m.parse().ok().filter(|m| *m < 60).ok_or_else(bad)?;
        f64::from(h * 60 + m)
    } else if let Ok(m) = t.parse::<f64>() {
        m
    } else if let Some((h, rest)) = t.split_once('h') {
        let h: f64 = h.parse().map_err(|_| bad())?;
        let rest = rest
            .trim_start_matches("ours")
            .trim_start_matches("our")
            .trim_start_matches("rs")
            .trim_start_matches('r');
        let m: f64 = match rest
            .trim_end_matches("mins")
            .trim_end_matches("min")
            .trim_end_matches('m')
        {
            "" => 0.0,
            m => m.parse().map_err(|_| bad())?,
        };
        h * 60.0 + m
    } else {
        let m = t
            .trim_end_matches("minutes")
            .trim_end_matches("mins")
            .trim_end_matches("min")
            .trim_end_matches('m');
        m.parse().map_err(|_| bad())?
    };
    let m = total.round() as i64;
    if !(1..=MAX).contains(&m) {
        return Err(Fail::new(format!(
            "{text:?} is out of range; give from 1m to {}h",
            MAX / 60
        )));
    }
    Ok(m)
}

/// An estimate flag: minutes, or null for none / clear.
pub fn flag(text: &str, day: Option<i64>) -> Result<Value, Fail> {
    if matches!(
        text.trim().to_ascii_lowercase().as_str(),
        "none" | "clear" | "no" | "-"
    ) {
        return Ok(Value::Null);
    }
    Ok(json!(minutes(text, day)?))
}

/// A budget length: hours a week, a day's length or a habit's minutes.
/// none clears it, and 0 is allowed (a week with no hours for a space).
pub fn length(text: &str) -> Result<Value, Fail> {
    let t = text.trim().to_ascii_lowercase();
    if matches!(t.as_str(), "none" | "clear" | "no" | "-") {
        return Ok(Value::Null);
    }
    let digits = t.trim_end_matches(['h', 'm']);
    if !digits.is_empty() && digits.chars().all(|c| c == '0') {
        return Ok(json!(0));
    }
    Ok(json!(minutes(text, None)?))
}

/// An estimate as people say it: 45m, 2h, 1h30.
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
    fn reads_estimates() {
        for (text, want) in [
            ("45m", 45),
            ("45", 45),
            ("2h", 120),
            ("1h30", 90),
            ("1h30m", 90),
            ("1h 30m", 90),
            ("1.5h", 90),
            ("1:30", 90),
            ("3 hours", 180),
            ("20 min", 20),
        ] {
            assert_eq!(minutes(text, None).ok(), Some(want), "{text}");
        }
        for text in ["", "soon", "0", "1x", "1:75", "2000h"] {
            assert!(minutes(text, None).is_err(), "{text}");
        }
        assert!(
            minutes("1d", None)
                .unwrap_err()
                .message
                .contains("no day length yet")
        );
        assert_eq!(minutes("2d", Some(480)).ok(), Some(960));
        assert_eq!(minutes("1.5 days", Some(480)).ok(), Some(720));
        assert!(minutes("xd", Some(480)).is_err());
    }

    #[test]
    fn flags_and_shows() {
        assert_eq!(flag("none", None).ok(), Some(Value::Null));
        assert_eq!(flag("1h", None).ok(), Some(json!(60)));
        assert_eq!(show(45), "45m");
        assert_eq!(show(120), "2h");
        assert_eq!(show(65), "1h05");
    }
}
