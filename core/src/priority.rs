//! Priority words: urgent, high, medium, low and none, their short forms
//! (u, h, med, m, l, no) or 0 to 4, with or without a leading `!`.
//! slate keeps priority as a number: 1 is urgent, 4 low, 0 none.

/// Each priority's name, by number.
pub const NAMES: [&str; 5] = ["none", "urgent", "high", "medium", "low"];

/// The number for a priority word.
pub fn parse(word: &str) -> Option<i64> {
    Some(
        match word
            .trim()
            .trim_start_matches('!')
            .to_ascii_lowercase()
            .as_str()
        {
            "urgent" | "u" | "1" => 1,
            "high" | "h" | "2" => 2,
            "medium" | "med" | "m" | "3" => 3,
            "low" | "l" | "4" => 4,
            "none" | "no" | "0" => 0,
            _ => return None,
        },
    )
}

/// A priority's name: none for 0 or anything unknown.
pub fn name(p: i64) -> &'static str {
    usize::try_from(p)
        .ok()
        .and_then(|p| NAMES.get(p))
        .copied()
        .unwrap_or("none")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_and_numbers() {
        for (word, want) in [
            ("urgent", 1),
            ("!high", 2),
            ("Med", 3),
            ("l", 4),
            ("none", 0),
            ("0", 0),
        ] {
            assert_eq!(parse(word), Some(want), "{word}");
        }
        for bad in ["", "soon", "5", "!", "hi"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        for (p, n) in NAMES.iter().enumerate() {
            assert_eq!(parse(n), Some(p as i64));
            assert_eq!(name(p as i64), *n);
        }
        assert_eq!(name(9), "none");
    }
}
