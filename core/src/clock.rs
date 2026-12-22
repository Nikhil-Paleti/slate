//! Times of day as people type them: 10:00, 9:30, 10am, 3pm, 9:30 PM.
//! slate keeps them as 24-hour HH:MM.

/// Hour and minute in `text`, which needs minutes (9:30) or am/pm (3pm):
/// a bare number is a time only where [`read_loose`] is used.
pub fn read(text: &str) -> Option<(u8, u8)> {
    parse(text, false)
}

/// Like [`read`], but a bare hour counts too (9 is 9:00), for places where
/// nothing else could be meant, like a time entry's start.
pub fn read_loose(text: &str) -> Option<(u8, u8)> {
    parse(text, true)
}

/// `text` as slate keeps it, HH:MM, if [`read`] can read it.
pub fn hhmm(text: &str) -> Option<String> {
    read(text).map(|(h, m)| format!("{h:02}:{m:02}"))
}

/// Whether `s` is already a time as slate keeps it: exactly HH:MM, 24-hour.
pub fn is_hhmm(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 5
        && b[2] == b':'
        && [0, 1, 3, 4].iter().all(|&i| b[i].is_ascii_digit())
        && (b[0] - b'0') * 10 + (b[1] - b'0') < 24
        && (b[3] - b'0') * 10 + (b[4] - b'0') < 60
}

fn parse(text: &str, bare_hour: bool) -> Option<(u8, u8)> {
    let t = text.trim().to_ascii_lowercase().replace(' ', "");
    let (body, half) = if let Some(b) = t.strip_suffix("am") {
        (b, Some(false))
    } else if let Some(b) = t.strip_suffix("pm") {
        (b, Some(true))
    } else {
        (t.as_str(), None)
    };
    let (h, m) = match body.split_once(':') {
        Some((h, m)) if m.len() == 2 => (h, m),
        Some(_) => return None,
        None if half.is_some() || bare_hour => (body, "00"),
        None => return None,
    };
    let digits = |s: &str| !s.is_empty() && s.len() <= 2 && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(h) || !digits(m) {
        return None;
    }
    let (h, m): (u8, u8) = (h.parse().ok()?, m.parse().ok()?);
    if m > 59 {
        return None;
    }
    let h = match half {
        Some(pm) if (1..=12).contains(&h) => h % 12 + if pm { 12 } else { 0 },
        Some(_) => return None,
        None if h > 23 => return None,
        None => h,
    };
    Some((h, m))
}

#[cfg(test)]
mod tests {
    use super::*;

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
            ("2:30 pm", "14:30"),
            ("23:59", "23:59"),
        ] {
            assert_eq!(hhmm(text).as_deref(), Some(want), "{text}");
        }
        for bad in [
            "24:00", "13pm", "0am", "9:5", "9", "noon", "", "10:60", "+9:00",
        ] {
            assert_eq!(read(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_bare_hour_where_allowed() {
        assert_eq!(read_loose("9"), Some((9, 0)));
        assert_eq!(read_loose("17:30"), Some((17, 30)));
        assert_eq!(read_loose("25"), None);
        assert_eq!(read_loose("9:7"), None);
    }

    #[test]
    fn stored_times() {
        assert!(is_hhmm("09:30"));
        assert!(is_hhmm("23:59"));
        for bad in ["9:30", "24:00", "12:60", "12-30", "ab:cd", "12:300"] {
            assert!(!is_hhmm(bad), "{bad}");
        }
    }
}
