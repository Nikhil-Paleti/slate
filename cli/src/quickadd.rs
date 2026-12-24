//! The quick-add line, read the way the web app reads it:
//! `Renew car registration 45m fri !high #errand @home` is the title "Renew
//! car registration", 45 minutes, to do on Friday, high priority, label
//! errand, topic Home.
//!
//!   45m 1h30   the estimate
//!   day        the day to do it: today, tomorrow, fri, next fri, dec 11,
//!              12/11, 2026-12-11; or the first and last in one word:
//!              wed-fri, 12/30-1/2
//!   due day    the deadline: due fri, due dec 11
//!   time       3pm, 10:00 or at 3pm: that time on its day, today with none
//!   repeat     every tue, every mon and wed, every weekday, every day, every
//!              week, month or year, or daily, weekly, monthly, yearly
//!   !urgent !high !medium !low !none (or !u !h !m !l, !1 to !4)
//!   #label     an existing label, or a new one made with the task
//!   @name      a topic, or else a space; its name without spaces works
//!
//! Words it doesn't recognise stay in the title, and a date or a length
//! never starts the title, so "Monday standup notes" stays as it is. A note
//! has only labels and an @name, so its other words are all its title.

use jiff::civil::Date;
use serde_json::Value;
use slate_core::repeat::{self, Often};

use crate::{dates, resolve::squash, view};

#[derive(Debug, Default, PartialEq)]
pub struct Parsed {
    pub title: String,
    pub priority: Option<i64>,
    /// Ids of existing labels named with #.
    pub labels: Vec<String>,
    /// # names with no label yet.
    pub new_labels: Vec<String>,
    pub topic: Option<String>,
    pub space: Option<String>,
    /// Minutes.
    pub estimate: Option<i64>,
    pub do_on: Option<Date>,
    /// The last day, when the line says several.
    pub do_until: Option<Date>,
    /// HH:MM.
    pub do_at: Option<String>,
    pub due: Option<Date>,
    /// How often it comes back.
    pub repeat: Option<Often>,
}

/// What the line can name, and what it's for.
pub struct Known<'a> {
    pub labels: &'a [Value],
    pub topics: &'a [Value],
    pub spaces: &'a [Value],
    pub today: Date,
    pub note: bool,
}

/// An estimate in one word, which needs its unit: 45m, 2h, 1h30.
fn length(word: &str) -> Option<i64> {
    let unit =
        word.contains(['h', 'm', 'H', 'M']) && word.starts_with(|c: char| c.is_ascii_digit());
    unit.then(|| slate_core::duration::minutes(word, None).ok())
        .flatten()
}

pub fn parse(text: &str, known: &Known<'_>) -> Parsed {
    let Known {
        labels,
        topics,
        spaces,
        today,
        note,
    } = *known;
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut out = Parsed::default();
    let mut used = vec![false; words.len()];
    let name = |v: &Value| v["name"].as_str().unwrap_or("").to_owned();
    let id = |v: &Value| v["id"].as_str().unwrap_or("").to_owned();

    let mut i = 0;
    while i < words.len() {
        let w = words[i];
        if !note && w.len() > 1 && w.starts_with('!') {
            if let Some(p) = view::priority(&w[1..]) {
                out.priority = Some(p);
                used[i] = true;
            }
        } else if w.len() > 1 && w.starts_with('#') {
            let want = &w[1..];
            let found = labels
                .iter()
                .find(|l| name(l).eq_ignore_ascii_case(want) || squash(&name(l)) == squash(want));
            match found {
                Some(l) if !out.labels.contains(&id(l)) => out.labels.push(id(l)),
                Some(_) => {}
                None if !out.new_labels.iter().any(|n| n.eq_ignore_ascii_case(want)) => {
                    out.new_labels.push(want.to_owned())
                }
                None => {}
            }
            used[i] = true;
        } else if w.len() > 1 && w.starts_with('@') {
            // The whole name wins over the start of one, and a topic over a
            // space, as in the web app.
            let want = squash(&w[1..]);
            let whole = |v: &&Value| squash(&name(v)) == want;
            let start = |v: &&Value| squash(&name(v)).starts_with(&want);
            let topic = topics.iter().find(whole).or_else(|| {
                let space = spaces.iter().any(|s| whole(&s));
                topics.iter().find(start).filter(|_| !space)
            });
            let space = spaces.iter().find(whole).or(spaces.iter().find(start));
            if let Some(t) = topic {
                (out.topic, out.space) = (Some(id(t)), None);
                used[i] = true;
            } else if let Some(s) = space {
                (out.topic, out.space) = (None, Some(id(s)));
                used[i] = true;
            }
        } else if i > 0 && !note {
            if let Some(take) = planned(&words, i, today, &mut out) {
                used[i..i + take].iter_mut().for_each(|u| *u = true);
                i += take;
                continue;
            }
        }
        i += 1;
    }
    out.title = words
        .iter()
        .zip(&used)
        .filter(|(_, u)| !**u)
        .map(|(w, _)| *w)
        .collect::<Vec<_>>()
        .join(" ");
    out
}

/// Reads an estimate, a day, a deadline, a time or a repeat at `line[i]` into `out`;
/// returns how many words it took. Only the first of each counts, so a
/// second one stays in the title.
fn planned(line: &[&str], i: usize, today: Date, out: &mut Parsed) -> Option<usize> {
    let words = &line[i..];
    if let Some(m) = length(words[0]).filter(|_| out.estimate.is_none()) {
        out.estimate = Some(m);
        return Some(1);
    }
    if words[0].eq_ignore_ascii_case("due") {
        let (due, take) = dates::read(&words[1..], today).filter(|_| out.due.is_none())?;
        out.due = Some(due);
        return Some(take + 1);
    }
    if out.do_on.is_none() {
        // "every mon-fri" isn't one stretch of days.
        let days = match line[i - 1].eq_ignore_ascii_case("every") {
            true => dates::read(words, today).map(|(d, take)| (d, None, take)),
            false => dates::read_days(words, today),
        };
        if let Some((day, until, take)) = days {
            (out.do_on, out.do_until) = (Some(day), until);
            return Some(take);
        }
    }
    let at = usize::from(words[0].eq_ignore_ascii_case("at"));
    let time = words.get(at).and_then(|w| dates::clock(w));
    if let Some(time) = time.filter(|_| out.do_at.is_none()) {
        out.do_at = Some(time);
        return Some(at + 1);
    }
    let (often, take) = repeat::read(words).filter(|_| out.repeat.is_none())?;
    out.repeat = Some(often);
    Some(take)
}

/// The colour the web app gives a label made from quick-add.
pub use slate_core::labels::color as label_color;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SUN: Date = jiff::civil::date(2026, 12, 6);

    fn parse(text: &str) -> Parsed {
        let labels = [json!({"id": "e", "name": "errand"})];
        let topics = [
            json!({"id": "h", "name": "Home"}),
            json!({"id": "q", "name": "Q1 planning"}),
        ];
        let spaces = [
            json!({"id": "g", "name": "Garden"}),
            json!({"id": "s", "name": "Q1"}),
        ];
        super::parse(
            text,
            &Known {
                labels: &labels,
                topics: &topics,
                spaces: &spaces,
                today: SUN,
                note: false,
            },
        )
    }

    #[test]
    fn reads_the_example_from_the_design() {
        let p = parse("Renew car registration 45m !high #errand fri @home due dec 24");
        assert_eq!(
            p,
            Parsed {
                title: "Renew car registration".into(),
                priority: Some(2),
                labels: vec!["e".into()],
                new_labels: vec![],
                topic: Some("h".into()),
                space: None,
                estimate: Some(45),
                do_on: Some(jiff::civil::date(2026, 12, 11)),
                do_until: None,
                do_at: None,
                due: Some(jiff::civil::date(2026, 12, 24)),
                repeat: None,
            }
        );
    }

    #[test]
    fn leaves_the_title_alone_where_nothing_matches() {
        let p = parse("Monday standup notes @nowhere !soon");
        assert_eq!(p.title, "Monday standup notes @nowhere !soon");
        assert_eq!((p.do_on, p.priority, p.topic), (None, None, None));
    }

    #[test]
    fn topics_without_spaces_and_new_labels() {
        let p = parse("Draft goals @q1p #planning #Planning !1 next mon");
        assert_eq!(p.title, "Draft goals");
        assert_eq!(p.topic.as_deref(), Some("q"));
        assert_eq!(p.new_labels, ["planning"]);
        assert_eq!(p.priority, Some(1));
        assert_eq!(p.do_on, Some(jiff::civil::date(2026, 12, 14)));
    }

    #[test]
    fn a_first_and_a_last_day() {
        let day = |d| Some(jiff::civil::date(2026, 12, d));
        let p = parse("Paint the shed 6h wed-fri");
        assert_eq!(p.title, "Paint the shed");
        assert_eq!((p.do_on, p.do_until), (day(9), day(11)));
        for text in ["Mon-fri hours", "Water the plants every mon-fri"] {
            let p = parse(text);
            assert_eq!((p.title.as_str(), p.do_on, p.do_until), (text, None, None));
        }
    }

    #[test]
    fn a_repeat_beside_the_rest() {
        let p = parse("Take the trash out 5m every tue and fri 8pm !high");
        assert_eq!(p.title, "Take the trash out");
        assert_eq!((p.estimate, p.do_at.as_deref()), (Some(5), Some("20:00")));
        assert_eq!((p.repeat, p.do_on), (Some(Often::Days(vec![2, 5])), None));
        let p = parse("Pay the bills monthly dec 31");
        assert_eq!(p.title, "Pay the bills");
        assert_eq!(p.repeat, Some(Often::Month));
        assert_eq!(p.do_on, Some(jiff::civil::date(2026, 12, 31)));
        // Only the first counts, and one never starts the title.
        assert_eq!(parse("Weekly review").repeat, None);
        assert_eq!(parse("Run every mon every tue").title, "Run every");
    }

    #[test]
    fn times_days_and_lengths() {
        let p = parse("Call the bank at 3pm tomorrow 1h30");
        assert_eq!(p.title, "Call the bank");
        assert_eq!(p.do_at.as_deref(), Some("15:00"));
        assert_eq!(p.do_on, Some(jiff::civil::date(2026, 12, 7)));
        assert_eq!(p.estimate, Some(90));
        // A number alone, a second length and an unread "due" stay.
        let p = parse("2h hike with 4 friends 30m due to 1h");
        assert_eq!(p.title, "2h hike with 4 friends due to 1h");
        assert_eq!(p.estimate, Some(30));
    }

    #[test]
    fn a_name_is_a_topic_or_a_space() {
        let named = |text: &str| {
            let p = parse(text);
            (p.topic, p.space)
        };
        assert_eq!(named("Weed @garden"), (None, Some("g".into())));
        assert_eq!(named("Weed @gar"), (None, Some("g".into())));
        assert_eq!(
            named("Plan @q1"),
            (None, Some("s".into())),
            "the whole name"
        );
        assert_eq!(named("Plan @q1plan"), (Some("q".into()), None));
    }

    #[test]
    fn a_note_keeps_its_words() {
        let known = Known {
            labels: &[],
            topics: &[json!({"id": "h", "name": "Home"})],
            spaces: &[],
            today: SUN,
            note: true,
        };
        let p = super::parse("Open 24h fri !high @home", &known);
        assert_eq!(p.title, "Open 24h fri !high");
        assert_eq!(p.topic.as_deref(), Some("h"));
    }

    #[test]
    fn colours_match_the_web_app() {
        // Worked out with labelColor in web/src/lib/quickadd.ts.
        assert_eq!(label_color("health"), "#8e4ec6");
        assert_eq!(label_color("Health"), "#8e4ec6");
        assert_eq!(label_color("errand"), "#12a594");
    }
}
