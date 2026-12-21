//! Position keys: strings that sort in the order the person put things in.
//! Used for checklist items, and by the migration that made old notes tasks.

const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";

/// A key that sorts after `a`, as the web app's `between(a, null)` makes it
/// (web/src/lib/order.ts). `None` if `a` has characters it wouldn't write.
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
        assert_eq!(after("").as_deref(), Some("i"));
        assert_eq!(after("i").as_deref(), Some("r"));
        assert_eq!(after("z").as_deref(), Some("zi"));
        assert_eq!(after("A"), None);
    }
}
