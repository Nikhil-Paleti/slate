//! A task's short id: 8 random characters, like `7k3m9x2q`. The device that
//! makes the task makes its id, so one made offline has it at once.
//!
//! The characters are the digits and the letters but i, l, o and u, so no
//! two look alike. That's 32 of them, 5 bits each: 40 random bits in all.
//! With 20,000 tasks, the chance that any two ever match is about 1 in 5,500.
//! testdata/short_ids.json holds examples the web app's copy is tested on too.

const ALPHABET: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";

/// How many characters an id has.
pub const LEN: usize = 8;
/// The fewest characters of an id that can stand for it in the terminal.
pub const MIN_PREFIX: usize = 3;

/// The id for 5 random bytes.
pub fn encode(random: [u8; 5]) -> String {
    let bits = random.iter().fold(0u64, |n, b| n << 8 | u64::from(*b));
    (0..LEN)
        .rev()
        .map(|i| char::from(ALPHABET[(bits >> (5 * i) & 31) as usize]))
        .collect()
}

/// A whole id as slate writes it, however it was typed: in capitals, or with
/// o for 0 and i or l for 1. None for anything that can't be an id.
pub fn read(given: &str) -> Option<String> {
    characters(given).filter(|id| id.len() == LEN)
}

/// The start of an id, at least [`MIN_PREFIX`] characters of it, read the
/// same way.
pub fn read_start(given: &str) -> Option<String> {
    characters(given).filter(|id| (MIN_PREFIX..=LEN).contains(&id.len()))
}

fn characters(given: &str) -> Option<String> {
    given
        .trim()
        .chars()
        .map(|c| match c.to_ascii_lowercase() {
            'o' => Some('0'),
            'i' | 'l' => Some('1'),
            c if c.is_ascii() && ALPHABET.contains(&(c as u8)) => Some(c),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn examples() -> Value {
        serde_json::from_str(include_str!("../testdata/short_ids.json")).unwrap()
    }

    #[test]
    fn bytes_make_ids() {
        for e in examples()["encode"].as_array().unwrap() {
            let bytes: Vec<u8> = serde_json::from_value(e["bytes"].clone()).unwrap();
            let id = encode(bytes.try_into().unwrap());
            assert_eq!(id, e["id"]);
            assert_eq!(read(&id).as_ref(), Some(&id), "an id reads as itself");
        }
    }

    #[test]
    fn ids_read_however_they_are_typed() {
        for e in examples()["read"].as_array().unwrap() {
            let given = e["given"].as_str().unwrap();
            assert_eq!(read(given).as_deref(), e["id"].as_str(), "{given:?}");
        }
    }

    #[test]
    fn a_start_needs_three_characters() {
        assert_eq!(read_start("7K3").as_deref(), Some("7k3"));
        assert_eq!(read_start("7k3m9x2q").as_deref(), Some("7k3m9x2q"));
        for bad in ["7k", "", "PER-12", "7k3m9x2q0"] {
            assert_eq!(read_start(bad), None, "{bad:?}");
        }
    }
}
