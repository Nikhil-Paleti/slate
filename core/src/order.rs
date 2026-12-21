//! Position keys, as the web app makes them (web/src/lib/order.ts): short
//! base-36 strings that sort in the order wanted. Checklist items, notes
//! and the CLI's moves all use them.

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

/// A key that sorts after `a` and before `b` (`""` is the start, `None` the
/// end), like `between` in the web app. `None` when there's no room.
pub fn between(a: &str, b: Option<&str>) -> Option<String> {
    let Some(b) = b else { return after(a) };
    let digit = |c: u8| DIGITS.iter().position(|&d| d == c);
    if a >= b || !a.bytes().chain(b.bytes()).all(|c| digit(c).is_some()) {
        return None;
    }
    let mut out = String::new();
    let mut upper = Some(b.as_bytes());
    for i in 0..64 {
        let da = a.as_bytes().get(i).map_or(0, |&c| digit(c).unwrap_or(0));
        let db = upper.map_or(DIGITS.len(), |u| {
            u.get(i).map_or(DIGITS.len(), |&c| digit(c).unwrap_or(0))
        });
        if da == db {
            out.push(DIGITS[da] as char);
            continue;
        }
        let mid = (da + db) / 2;
        if mid > da {
            out.push(DIGITS[mid] as char);
            return (a < out.as_str() && out.as_str() < b).then_some(out);
        }
        out.push(DIGITS[da] as char);
        upper = None;
    }
    None
}

/// Fresh, evenly spread keys for n items in order, like the web app's.
pub fn spread(n: usize) -> Vec<String> {
    let base = DIGITS.len();
    let width = if n < 30 {
        2
    } else if n < 1200 {
        3
    } else {
        4
    };
    let room = base.pow(width);
    (0..n)
        .map(|k| {
            let mut v = (((k + 1) * room) as f64 / (n + 1) as f64).round() as usize;
            let mut s = vec![0u8; width as usize];
            for d in (0..width as usize).rev() {
                s[d] = DIGITS[v % base];
                v /= base;
            }
            if s.last() == Some(&b'0') {
                *s.last_mut().expect("width > 0") = b'1';
            }
            String::from_utf8(s).expect("ascii")
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{after, between, spread};

    #[test]
    fn keys_sort_between() {
        // Same answers as between(a, b) in the web app.
        assert_eq!(between("", Some("i")).as_deref(), Some("9"));
        assert_eq!(between("i", Some("r")).as_deref(), Some("m"));
        assert_eq!(between("i", Some("j")).as_deref(), Some("ii"));
        assert_eq!(between("i", None).as_deref(), Some("r"));
        assert_eq!(between("r", Some("i")), None);
        assert_eq!(between("i", Some("i")), None);
        let keys = spread(3);
        assert_eq!(keys, ["91", "i1", "r1"]);
        assert!(keys.windows(2).all(|w| w[0] < w[1]));
    }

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
