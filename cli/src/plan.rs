//! The plan a new task needs: how long it should take and the day to do
//! it. What the line and the flags leave out is asked for at a terminal;
//! anywhere else the command says what's missing.

use std::io::{BufRead, IsTerminal, Write};

use jiff::civil::Date;

use crate::out::{EXIT_FAILED, Fail};
use crate::{dates, estimate};

/// What `slate add` says when it can't ask.
const MISSING: &str = "a task needs an estimate and a day: add 45m fri to the line, \
     or -e 45m --on fri (--note saves it as a note instead)";

/// The estimate in minutes and the day, both known.
pub type Plan = (i64, Date);

/// Fills in what `estimate` and `day` lack by asking, or fails when there's
/// no terminal. `None` when he leaves an answer empty: it's a note then.
pub fn complete(
    estimate: Option<i64>,
    day: Option<Date>,
    today: Date,
    json: bool,
) -> Result<Option<Plan>, Fail> {
    if let (Some(e), Some(d)) = (estimate, day) {
        return Ok(Some((e, d)));
    }
    let stdin = std::io::stdin();
    if json || !stdin.is_terminal() || !std::io::stderr().is_terminal() {
        return Err(Fail {
            code: "needs_plan",
            message: MISSING.into(),
            exit: EXIT_FAILED,
        });
    }
    ask(
        estimate,
        day,
        today,
        &mut stdin.lock(),
        &mut std::io::stderr(),
    )
}

fn ask(
    estimate: Option<i64>,
    day: Option<Date>,
    today: Date,
    from: &mut dyn BufRead,
    to: &mut dyn Write,
) -> Result<Option<Plan>, Fail> {
    let estimate = match estimate {
        Some(e) => e,
        None => match answer("How long? (45m, 2h; empty for a note) ", from, to, |s| {
            estimate::minutes(s)
        })? {
            Some(e) => e,
            None => return Ok(None),
        },
    };
    let day = match day {
        Some(d) => d,
        None => match answer(
            "Which day? (today, fri; empty for a note) ",
            from,
            to,
            |s| dates::flag(s, today)?.ok_or_else(|| "a task needs a day".into()),
        )? {
            Some(d) => d,
            None => return Ok(None),
        },
    };
    Ok(Some((estimate, day)))
}

/// One answer, asked again until it can be read. `None` when it's empty.
fn answer<T>(
    question: &str,
    from: &mut dyn BufRead,
    to: &mut dyn Write,
    read: impl Fn(&str) -> Result<T, Fail>,
) -> Result<Option<T>, Fail> {
    loop {
        let _ = write!(to, "{question}");
        let _ = to.flush();
        let mut line = String::new();
        from.read_line(&mut line)
            .map_err(|e| format!("reading the answer: {e}"))?;
        if line.trim().is_empty() {
            return Ok(None);
        }
        match read(line.trim()) {
            Ok(v) => return Ok(Some(v)),
            Err(e) => {
                let _ = writeln!(to, "{}", e.message);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUN: Date = jiff::civil::date(2026, 12, 6);
    const FRI: Date = jiff::civil::date(2026, 12, 11);

    fn asked(estimate: Option<i64>, day: Option<Date>, typed: &str) -> (Option<Plan>, String) {
        let mut out = Vec::new();
        let plan = ask(estimate, day, SUN, &mut typed.as_bytes(), &mut out).unwrap();
        (plan, String::from_utf8(out).unwrap())
    }

    #[test]
    fn asks_for_what_is_missing() {
        assert_eq!(asked(None, None, "45m\nfri\n").0, Some((45, FRI)));
        let (plan, said) = asked(Some(30), None, "fri\n");
        assert_eq!(plan, Some((30, FRI)));
        assert!(!said.contains("How long"), "{said}");
        let (plan, said) = asked(None, Some(FRI), "2h\n");
        assert_eq!(plan, Some((120, FRI)));
        assert!(!said.contains("Which day"), "{said}");
    }

    #[test]
    fn asks_again_and_takes_empty_as_a_note() {
        let (plan, said) = asked(None, None, "soon\n1h\nnone\nfri\n");
        assert_eq!(plan, Some((60, FRI)));
        assert!(said.contains("can't read the estimate \"soon\""), "{said}");
        assert_eq!(said.matches("Which day?").count(), 2, "{said}");
        assert_eq!(asked(None, None, "\n").0, None);
        assert_eq!(asked(None, None, "1h\n\n").0, None);
        assert_eq!(asked(None, None, "").0, None, "the end of the input");
    }
}
