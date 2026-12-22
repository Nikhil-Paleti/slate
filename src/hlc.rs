//! Hybrid logical clocks.
//!
//! An HLC is wall-clock milliseconds plus a counter plus the node (device)
//! that made it. It always moves forward, even if the wall clock steps back,
//! and orders events across devices well enough for last-writer-wins.
//!
//! The text form `0001733450000000-00000-<node>` sorts the same as the clock,
//! so SQLite and clients can compare them as plain strings.

use std::fmt;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

/// Highest counter value before the clock borrows a millisecond.
const MAX_COUNTER: u32 = 99_999;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Hlc {
    pub ms: u64,
    pub counter: u32,
    pub node: String,
}

impl fmt::Display for Hlc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:016}-{:05}-{}", self.ms, self.counter, self.node)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct ParseError;

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid hlc, expected <16 digit ms>-<5 digit counter>-<node>")
    }
}

impl std::error::Error for ParseError {}

impl FromStr for Hlc {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, ParseError> {
        let mut parts = s.splitn(3, '-');
        let (ms, counter, node) = (
            parts.next().ok_or(ParseError)?,
            parts.next().ok_or(ParseError)?,
            parts.next().ok_or(ParseError)?,
        );
        let digits = |p: &str, n: usize| p.len() == n && p.bytes().all(|b| b.is_ascii_digit());
        if !digits(ms, 16) || !digits(counter, 5) || !valid_node(node) {
            return Err(ParseError);
        }
        Ok(Hlc {
            ms: ms.parse().map_err(|_| ParseError)?,
            counter: counter.parse().map_err(|_| ParseError)?,
            node: node.to_owned(),
        })
    }
}

impl Hlc {
    /// The next stamp after this one, made by `node`: it sorts after this
    /// one whatever the two nodes are called.
    pub fn just_after(&self, node: &str) -> Hlc {
        let (ms, counter) = if self.counter >= MAX_COUNTER {
            (self.ms + 1, 0)
        } else {
            (self.ms, self.counter + 1)
        };
        Hlc {
            ms,
            counter,
            node: node.to_owned(),
        }
    }
}

/// Node ids are 1-64 chars of ASCII letters, digits, `_` and `-`.
pub fn valid_node(node: &str) -> bool {
    (1..=64).contains(&node.len())
        && node
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Wall-clock time in Unix milliseconds.
pub fn wall_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// A node's clock.
#[derive(Debug, Clone)]
pub struct Clock {
    ms: u64,
    counter: u32,
    node: String,
}

impl Clock {
    pub fn new(node: impl Into<String>) -> Self {
        let node = node.into();
        assert!(valid_node(&node), "invalid node id {node:?}");
        Self {
            ms: 0,
            counter: 0,
            node,
        }
    }

    /// A new timestamp for a local event, given the wall clock.
    pub fn tick(&mut self, wall: u64) -> Hlc {
        if wall > self.ms {
            self.ms = wall;
            self.counter = 0;
        } else {
            self.bump();
        }
        self.stamp()
    }

    /// Moves the clock past a timestamp seen from another node.
    pub fn observe(&mut self, seen: &Hlc, wall: u64) {
        let ms = wall.max(self.ms).max(seen.ms);
        if ms == self.ms && ms == seen.ms {
            self.counter = self.counter.max(seen.counter);
            self.bump();
        } else if ms == self.ms {
            self.bump();
        } else if ms == seen.ms {
            self.ms = ms;
            self.counter = seen.counter;
            self.bump();
        } else {
            self.ms = ms;
            self.counter = 0;
        }
    }

    fn bump(&mut self) {
        if self.counter >= MAX_COUNTER {
            self.ms += 1;
            self.counter = 0;
        } else {
            self.counter += 1;
        }
    }

    fn stamp(&self) -> Hlc {
        Hlc {
            ms: self.ms,
            counter: self.counter,
            node: self.node.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_round_trips_and_sorts_like_the_clock() {
        let a = Hlc {
            ms: 9,
            counter: 10,
            node: "mac-1".into(),
        };
        let b = Hlc {
            ms: 10,
            counter: 0,
            node: "a".into(),
        };
        assert_eq!(a.to_string(), "0000000000000009-00010-mac-1");
        assert_eq!(a.to_string().parse::<Hlc>().unwrap(), a);
        assert!(a < b);
        assert!(a.to_string() < b.to_string());
    }

    #[test]
    fn rejects_bad_text() {
        for bad in [
            "",
            "1-2-x",
            "0000000000000009-00010-",
            "0000000000000009-0001x-n",
            "0000000000000009-00010-has space",
        ] {
            assert!(bad.parse::<Hlc>().is_err(), "{bad}");
        }
    }

    #[test]
    fn tick_moves_forward_when_the_wall_clock_steps_back() {
        let mut c = Clock::new("server");
        let a = c.tick(1000);
        let b = c.tick(900);
        let d = c.tick(1000);
        assert!(a < b && b < d);
        assert_eq!(b.ms, 1000);
    }

    #[test]
    fn observe_jumps_past_a_remote_clock() {
        let mut c = Clock::new("server");
        c.tick(1000);
        let remote = Hlc {
            ms: 5000,
            counter: 7,
            node: "phone".into(),
        };
        c.observe(&remote, 1000);
        let next = c.tick(1000);
        assert!(next > remote);
    }

    #[test]
    fn just_after_sorts_after_any_node() {
        let a = Hlc {
            ms: 9,
            counter: 10,
            node: "zz".into(),
        };
        let b = a.just_after("a");
        assert!(a < b && a.to_string() < b.to_string());
        let full = Hlc {
            ms: 9,
            counter: MAX_COUNTER,
            node: "zz".into(),
        };
        let next = full.just_after("a");
        assert_eq!((next.ms, next.counter), (10, 0));
        assert!(full.to_string() < next.to_string());
    }

    #[test]
    fn counter_overflow_borrows_a_millisecond() {
        let mut c = Clock::new("n");
        let mut last = c.tick(1);
        for _ in 0..(MAX_COUNTER + 5) {
            let next = c.tick(1);
            assert!(next > last);
            last = next;
        }
        assert_eq!(last.ms, 2);
    }
}
