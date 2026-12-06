//! The quick-add line, read the way the web app reads it:
//! `Renew car registration !high #errand fri @home` is the title "Renew car
//! registration", high priority, label errand, due Friday, project Home.
//!
//!   !urgent !high !medium !low !none (or !u !h !m !l, !1 to !4)
//!   #label     an existing label, or a new one made with the issue
//!   @project   a project in the space; its name without spaces works
//!   due        today, tomorrow, fri, next fri, dec 11, 12/11, 2026-12-11
//!
//! Words it doesn't recognise stay in the title, and a date never starts
//! the title, so "Monday standup notes" stays as it is.

use jiff::civil::Date;
use serde_json::Value;

use crate::{dates, resolve::squash, view};

#[derive(Debug, Default, PartialEq)]
pub struct Parsed {
    pub title: String,
    pub priority: Option<i64>,
    /// Ids of existing labels named with #.
    pub labels: Vec<String>,
    /// # names with no label yet.
    pub new_labels: Vec<String>,
    pub project: Option<String>,
    pub due: Option<Date>,
}

pub fn parse(text: &str, labels: &[Value], projects: &[Value], today: Date) -> Parsed {
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut out = Parsed::default();
    let mut used = vec![false; words.len()];
    let name = |v: &Value| v["name"].as_str().unwrap_or("").to_owned();
    let id = |v: &Value| v["id"].as_str().unwrap_or("").to_owned();

    let mut i = 0;
    while i < words.len() {
        let w = words[i];
        if w.len() > 1 && w.starts_with('!') {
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
            let want = squash(&w[1..]);
            let found = projects
                .iter()
                .find(|p| squash(&name(p)) == want)
                .or_else(|| {
                    projects
                        .iter()
                        .find(|p| squash(&name(p)).starts_with(&want))
                });
            if let Some(p) = found {
                out.project = Some(id(p));
                used[i] = true;
            }
        } else if i > 0 {
            if let Some((due, take)) = dates::read(&words[i..], today) {
                out.due = Some(due);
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

const LABEL_COLORS: [&str; 8] = [
    "#4b4acf", "#e07800", "#0b7f8f", "#c4165a", "#8944ab", "#248a3d", "#007aff", "#d70015",
];

/// The colour the web app gives a label made from quick-add.
pub fn label_color(name: &str) -> &'static str {
    let mut h: u32 = 0;
    for unit in name.to_lowercase().encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(u32::from(unit));
    }
    LABEL_COLORS[(h % LABEL_COLORS.len() as u32) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SUN: Date = jiff::civil::date(2026, 12, 6);

    fn parse(text: &str) -> Parsed {
        let labels = [json!({"id": "e", "name": "errand"})];
        let projects = [
            json!({"id": "h", "name": "Home"}),
            json!({"id": "q", "name": "Q1 planning"}),
        ];
        super::parse(text, &labels, &projects, SUN)
    }

    #[test]
    fn reads_the_example_from_the_design() {
        let p = parse("Renew car registration !high #errand fri @home");
        assert_eq!(
            p,
            Parsed {
                title: "Renew car registration".into(),
                priority: Some(2),
                labels: vec!["e".into()],
                new_labels: vec![],
                project: Some("h".into()),
                due: Some(jiff::civil::date(2026, 12, 11)),
            }
        );
    }

    #[test]
    fn leaves_the_title_alone_where_nothing_matches() {
        let p = parse("Monday standup notes @nowhere !soon");
        assert_eq!(p.title, "Monday standup notes @nowhere !soon");
        assert_eq!((p.due, p.priority, p.project), (None, None, None));
    }

    #[test]
    fn projects_without_spaces_and_new_labels() {
        let p = parse("Draft goals @q1 #planning #Planning !1 next mon");
        assert_eq!(p.title, "Draft goals");
        assert_eq!(p.project.as_deref(), Some("q"));
        assert_eq!(p.new_labels, ["planning"]);
        assert_eq!(p.priority, Some(1));
        assert_eq!(p.due, Some(jiff::civil::date(2026, 12, 14)));
    }

    #[test]
    fn colours_match_the_web_app() {
        // Same hash as web/src/lib/quickadd.ts labelColor.
        assert_eq!(label_color("health"), "#8944ab", "from the web app");
        assert_eq!(label_color("health"), label_color("Health"));
        assert!(label_color("x").starts_with('#'));
        let mut h: u32 = 0;
        for c in "ab".bytes() {
            h = h * 31 + u32::from(c);
        }
        assert_eq!(label_color("ab"), LABEL_COLORS[(h % 8) as usize]);
    }
}
