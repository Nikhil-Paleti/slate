//! Position keys, as the web app makes them (web/src/lib/order.ts): short
//! base-36 strings that sort in the order wanted.

const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";

/// A key that sorts after `a`, for putting something at the end of a
/// list. `None` if `a` has characters the web app wouldn't write.
pub fn after(a: &str) -> Option<String> {
    let digit = |c: u8| DIGITS.iter().position(|&d| d == c);
    let mut out = String::new();
    for i in 0..64 {
        let da = match a.as_bytes().get(i) {
            Some(&c) => digit(c)?,
            None => 0,
        };
        let mid = (da + DIGITS.len()) / 2;
        if mid > da {
            out.push(DIGITS[mid] as char);
            return (out.as_str() > a).then_some(out);
        }
        out.push(DIGITS[da] as char);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::after;

    #[test]
    fn keys_sort_after() {
        // Same answers as between(a, null) in the web app.
        assert_eq!(after("").as_deref(), Some("i"));
        assert_eq!(after("i").as_deref(), Some("r"));
        assert_eq!(after("r").as_deref(), Some("v"));
        assert_eq!(after("z").as_deref(), Some("zi"));
        assert_eq!(after("a5").as_deref(), Some("n"));
        assert_eq!(after("A"), None);
    }
}
