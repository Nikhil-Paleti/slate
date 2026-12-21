//! Reads how long something takes, as people type it: 90m, 1h30, 1h30m,
//! 1.5h, 1:30, 45 (minutes) or, once a space's day length is set, 1d.
//! The reading itself is slate_core's, shared with the `slate` command;
//! this words its errors for the server.

/// Minutes in `text`. `day` is the space's day length in minutes, if set.
pub fn minutes(text: &str, day: Option<i64>) -> Result<i64, String> {
    use slate_core::duration::{self, Error};
    duration::minutes(text, day).map_err(|e| match e {
        Error::Unreadable => format!("can't read the length {text:?}; try 90m, 1h, 1h30 or 1.5h"),
        Error::NeedsDay => "this space has no day length yet, so give hours, like 8h \
             (or set it with set_budget's day)"
            .into(),
        Error::OutOfRange => format!(
            "{text:?} is out of range; give from 1m to {}h",
            crate::model::MAX_ESTIMATE / 60
        ),
    })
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

pub use slate_core::duration::show;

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
