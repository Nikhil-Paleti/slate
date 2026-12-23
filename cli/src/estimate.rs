//! Estimates: how long a task should take, typed like 45m, 2h, 1h30 or
//! 1.5h. slate keeps them in whole minutes.

use serde_json::{Value, json};

use crate::out::Fail;

/// Minutes in an estimate: 45m, 2h, 1h30, 1h30m, 1.5h, 1:30 or 90. The
/// server reads lengths the same way (slate_core).
pub fn minutes(text: &str) -> Result<i64, Fail> {
    use slate_core::duration::{self, Error, MAX_MINUTES};
    duration::minutes(text, None).map_err(|e| match e {
        Error::OutOfRange => Fail::new(format!(
            "{text:?} is out of range; give from 1m to {}h",
            MAX_MINUTES / 60
        )),
        // Days ("2d") too: slate counts in hours and minutes.
        _ => Fail::new(format!(
            "can't read the estimate {text:?}; try 45m, 2h, 1h30 or 1.5h"
        )),
    })
}

/// An estimate flag: minutes, or null for none / clear.
pub fn flag(text: &str) -> Result<Value, Fail> {
    if matches!(
        text.trim().to_ascii_lowercase().as_str(),
        "none" | "clear" | "no" | "-"
    ) {
        return Ok(Value::Null);
    }
    Ok(json!(minutes(text)?))
}

/// An estimate as people say it: 45m, 2h, 1h30.
pub use slate_core::duration::show;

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
            assert_eq!(minutes(text).ok(), Some(want), "{text}");
        }
        for text in ["", "soon", "0", "1x", "1:75", "2000h", "2d", "xd"] {
            assert!(minutes(text).is_err(), "{text}");
        }
    }

    #[test]
    fn flags_and_shows() {
        assert_eq!(flag("none").ok(), Some(Value::Null));
        assert_eq!(flag("1h").ok(), Some(json!(60)));
        assert_eq!(show(45), "45m");
        assert_eq!(show(120), "2h");
        assert_eq!(show(65), "1h05");
    }
}
