//! How tasks look in the terminal.

use std::collections::HashMap;

use jiff::civil::Date;
use serde_json::Value;

use crate::dates::{self, When};
use crate::out::Style;

/// "in progress", "started", "doing" -> in_progress, and so on.
pub fn status(word: &str) -> Option<&'static str> {
    let w = word.trim().to_ascii_lowercase().replace([' ', '-'], "_");
    Some(match w.as_str() {
        "backlog" | "b" => "backlog",
        "todo" | "t" | "open" => "todo",
        "in_progress" | "inprogress" | "progress" | "started" | "doing" | "wip" | "p" => {
            "in_progress"
        }
        "done" | "d" | "closed" | "complete" | "completed" => "done",
        "canceled" | "cancelled" | "cancel" | "c" => "canceled",
        _ => return None,
    })
}

pub fn status_name(s: &str) -> &str {
    match s {
        "backlog" => "Backlog",
        "todo" => "Todo",
        "in_progress" => "In progress",
        "done" => "Done",
        "canceled" => "Canceled",
        other => other,
    }
}

/// urgent/high/medium/low/none, their first letters, or 0-4.
pub use slate_core::priority::parse as priority;

pub fn priority_name(p: i64) -> &'static str {
    match p {
        1 => "Urgent",
        2 => "High",
        3 => "Medium",
        4 => "Low",
        _ => "No priority",
    }
}

/// A task's status, or that it's a note.
pub fn status_cell(st: Style, s: Option<&str>) -> String {
    let Some(s) = s else {
        return st.cyan("▪ Note");
    };
    let (mark, paint): (&str, fn(&Style, &str) -> String) = match s {
        "backlog" => ("◌", Style::dim),
        "todo" => ("○", |_, s| s.to_owned()),
        "in_progress" => ("◐", Style::yellow),
        "done" => ("●", Style::green),
        _ => ("⊘", Style::dim),
    };
    paint(&st, &format!("{mark} {}", status_name(s)))
}

fn priority_cell(st: Style, p: i64) -> String {
    match p {
        1 => st.red("Urgent"),
        2 => st.yellow("High"),
        3 => "Medium".into(),
        4 => st.dim("Low"),
        _ => st.dim("·"),
    }
}

pub fn due_cell(st: Style, due: &str, today: Date, closed: bool) -> String {
    let Ok(d) = due.parse::<Date>() else {
        return due.to_owned();
    };
    let (text, when) = dates::short(d, today);
    match when {
        _ if closed => st.dim(&text),
        When::Overdue => st.red(&text),
        When::Soon => st.yellow(&text),
        When::Later => text,
    }
}

/// Names for ids, so rows can show `#bug` and `@Launch`. Spaces are only for
/// the full view of one task.
#[derive(Default)]
pub struct Names {
    pub labels: HashMap<String, String>,
    pub topics: HashMap<String, String>,
    pub spaces: HashMap<String, String>,
}

impl Names {
    pub fn new(labels: &[Value], topics: &[Value]) -> Self {
        Names {
            labels: by_id(labels),
            topics: by_id(topics),
            ..Names::default()
        }
    }

    pub fn with_spaces(mut self, spaces: &[Value]) -> Self {
        self.spaces = by_id(spaces);
        self
    }
}

fn by_id(list: &[Value]) -> HashMap<String, String> {
    list.iter()
        .filter_map(|v| Some((v["id"].as_str()?.to_owned(), v["name"].as_str()?.to_owned())))
        .collect()
}

/// How long a task should take and the day to do it (red once missed), or
/// which of the two it lacks. A note and a subtask need neither.
fn plan_cells(st: Style, i: &Value, today: Date) -> Vec<String> {
    let status = i["status"].as_str();
    let closed = matches!(status, Some("done" | "canceled"));
    let estimate = i["estimate"].as_i64().filter(|_| status.is_some());
    let day = i["do_on"].as_str().filter(|_| status.is_some());
    let mut cells = Vec::new();
    if let Some(m) = estimate {
        cells.push(st.dim(&format!("~{}", crate::estimate::show(m))));
    }
    if let Some(day) = day {
        let at = i["do_at"].as_str().map(|t| format!(" {t}"));
        let short = |day: &str| match day.parse::<Date>() {
            Ok(d) => dates::short(d, today),
            Err(_) => (day.to_owned(), When::Later),
        };
        let (mut text, mut when) = short(day);
        if let Some(until) = i["do_until"].as_str() {
            // It's late only after the last of its days.
            let (last, then) = short(until);
            (text, when) = (format!("{text} to {last}"), then);
        }
        let text = text + &at.unwrap_or_default();
        cells.push(match when {
            _ if closed => st.dim(&text),
            When::Overdue => st.red(&text),
            _ => text,
        });
    }
    if status.is_some() && !closed && i["parent_id"].is_null() {
        match (estimate, day) {
            (None, None) => cells.push(st.dim("no plan")),
            (None, _) => cells.push(st.dim("no estimate")),
            (_, None) => cells.push(st.dim("no day")),
            _ => {}
        }
    }
    cells
}

/// One task as table cells: id, status, priority, then the title with its
/// labels, topic, subtask and checklist counts, plan and deadline.
pub fn row(st: Style, i: &Value, names: &Names, today: Date) -> Vec<String> {
    let closed = matches!(i["status"].as_str(), Some("done" | "canceled"));
    let mut title = i["title"].as_str().unwrap_or("").to_owned();
    if closed {
        title = st.dim(&title);
    }
    let mut extra = Vec::new();
    for id in i["labels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        let name = names.labels.get(id).map(String::as_str).unwrap_or(id);
        extra.push(st.magenta(&format!("#{name}")));
    }
    if let Some(p) = i["topic_id"].as_str() {
        let name = names.topics.get(p).map(String::as_str).unwrap_or(p);
        extra.push(st.cyan(&format!("@{}", name.replace(' ', ""))));
    }
    let subs = &i["subtasks"];
    if subs["total"].as_i64().unwrap_or(0) > 0 {
        extra.push(st.dim(&format!("{}/{}", subs["done"], subs["total"])));
    }
    let list = &i["checklist"];
    if list["total"].as_i64().unwrap_or(0) > 0 {
        extra.push(st.dim(&format!("☑{}/{}", list["done"], list["total"])));
    }
    extra.extend(plan_cells(st, i, today));
    if let Some(due) = i["due"].as_str() {
        extra.push(format!("due {}", due_cell(st, due, today, closed)));
    }
    if i["archived"].as_bool() == Some(true) {
        extra.push(st.dim("archived"));
    }
    if !extra.is_empty() {
        title = format!("{title}  {}", extra.join(" "));
    }
    vec![
        st.bold(i["short_id"].as_str().unwrap_or("?")),
        status_cell(st, i["status"].as_str()),
        priority_cell(st, i["priority"].as_i64().unwrap_or(0)),
        title,
    ]
}

/// The full view of one task for `slate show`.
pub fn detail(st: Style, i: &Value, parent: Option<&Value>, names: &Names, today: Date) -> String {
    let mut out = format!(
        "{}  {}\n",
        st.bold(i["short_id"].as_str().unwrap_or("?")),
        st.bold(i["title"].as_str().unwrap_or(""))
    );
    let ids: Vec<String> = [
        i["old_id"].as_str().map(|old| format!("was {old}")),
        i["link"].as_str().map(str::to_owned),
    ]
    .into_iter()
    .flatten()
    .collect();
    if !ids.is_empty() {
        out.push_str(&st.dim(&ids.join("  ")));
        out.push('\n');
    }
    let closed = matches!(i["status"].as_str(), Some("done" | "canceled"));
    let mut facts = vec![
        status_cell(st, i["status"].as_str()),
        priority_name(i["priority"].as_i64().unwrap_or(0)).to_owned(),
    ];
    if let Some(due) = i["due"].as_str() {
        facts.push(format!("due {}", due_cell(st, due, today, closed)));
    }
    if let Some(day) = i["do_on"].as_str() {
        let at = i["do_at"]
            .as_str()
            .map(|t| format!(" at {t}"))
            .unwrap_or_default();
        let days = match i["do_until"].as_str() {
            Some(until) => {
                let from = day
                    .parse()
                    .map_or(day.to_owned(), |d| dates::short(d, today).0);
                format!("{from} to {}", due_cell(st, until, today, closed))
            }
            None => due_cell(st, day, today, closed),
        };
        facts.push(format!("do on {days}{at}"));
    }
    match i["estimate"].as_i64() {
        Some(m) => facts.push(format!("est {}", crate::estimate::show(m))),
        None if matches!(i["status"].as_str(), Some("todo" | "in_progress")) => {
            facts.push(st.dim("no estimate"));
        }
        None => {}
    }
    if let Some(p) = i["topic_id"].as_str() {
        facts.push(st.cyan(&format!(
            "@{}",
            names.topics.get(p).map(String::as_str).unwrap_or(p)
        )));
    }
    let labels: Vec<String> = i["labels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|id| {
            st.magenta(&format!(
                "#{}",
                names.labels.get(id).map(String::as_str).unwrap_or(id)
            ))
        })
        .collect();
    if !labels.is_empty() {
        facts.push(labels.join(" "));
    }
    let spaces: Vec<&str> = i["spaces"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|id| names.spaces.get(id).map(String::as_str).unwrap_or(id))
        .collect();
    if !spaces.is_empty() {
        facts.push(format!("in {}", spaces.join(", ")));
    }
    out.push_str(&facts.join(&st.dim(" · ")));
    out.push('\n');
    if let Some(p) = parent {
        out.push_str(&st.dim(&format!(
            "Subtask of {} {}\n",
            p["short_id"].as_str().unwrap_or("?"),
            p["title"].as_str().unwrap_or("")
        )));
    }
    if let Some(time) = crate::time::summary(st, i) {
        out.push_str(&time);
        out.push('\n');
    }
    let description = i["description"].as_str().unwrap_or("").trim();
    if !description.is_empty() {
        out.push('\n');
        out.push_str(description);
        out.push('\n');
    }
    let items = i["checklist_items"].as_array().cloned().unwrap_or_default();
    if !items.is_empty() {
        out.push('\n');
        out.push_str(&crate::checklist::text(st, &items));
        out.push('\n');
    }
    let links = i["links"].as_array().cloned().unwrap_or_default();
    if !links.is_empty() {
        out.push('\n');
        out.push_str(&crate::links::text(st, &links));
        out.push('\n');
    }
    let children = i["children"].as_array().cloned().unwrap_or_default();
    if !children.is_empty() {
        let done = children.iter().filter(|c| c["status"] == "done").count();
        out.push_str(&format!(
            "\n{}\n",
            st.bold(&format!("Subtasks {done}/{}", children.len()))
        ));
        let rows: Vec<Vec<String>> = children
            .iter()
            .map(|c| {
                let mut r = row(st, c, names, today);
                r[0] = format!("  {}", r[0]);
                r
            })
            .collect();
        out.push_str(&crate::out::table(&rows));
        out.push('\n');
    }
    out.pop();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn words_for_status_and_priority() {
        assert_eq!(status("In Progress"), Some("in_progress"));
        assert_eq!(status("started"), Some("in_progress"));
        assert_eq!(status("cancelled"), Some("canceled"));
        assert_eq!(status("later"), None);
        assert_eq!(priority("!high"), Some(2));
        assert_eq!(priority("U"), Some(1));
        assert_eq!(priority("0"), Some(0));
        assert_eq!(priority("5"), None);
    }

    #[test]
    fn the_detail_view() {
        let st = Style { on: false };
        let names = Names::new(&[json!({"id": "e", "name": "errand"})], &[]);
        let i = json!({
            "short_id": "PER-3", "title": "Renew car registration", "status": "in_progress",
            "priority": 2, "labels": ["e"], "due": "2026-12-11", "do_on": "2026-12-09", "estimate": 90, "description": "Bring the **form**.\n",
            "children": [{"short_id": "PER-4", "title": "Find form", "status": "done", "priority": 0, "labels": []}],
            "checklist_items": [{"text": "Insurance card", "done": true}, {"text": "Smog check", "done": false}],
        });
        let parent = json!({"short_id": "PER-1", "title": "Car"});
        let today = jiff::civil::date(2026, 12, 6);
        assert_eq!(
            detail(st, &i, Some(&parent), &names, today),
            "PER-3  Renew car registration\n\
             ◐ In progress · High · due Fri · do on Wed · est 1h30 · #errand\n\
             Subtask of PER-1 Car\n\
             \n\
             Bring the **form**.\n\
             \n\
             Checklist 1/2\n  \
             1 ✓ Insurance card\n  \
             2 ○ Smog check\n\
             \n\
             Subtasks 1/1\n  \
             PER-4  ● Done  ·  Find form"
        );
    }

    #[test]
    fn a_row() {
        let st = Style { on: false };
        let names = Names::new(
            &[json!({"id": "e", "name": "errand"})],
            &[json!({"id": "h", "name": "Home Stuff"})],
        );
        let i = json!({
            "short_id": "PER-3", "title": "Renew car registration", "status": "todo",
            "priority": 2, "labels": ["e"], "topic_id": "h", "due": "2026-12-11",
            "estimate": 90, "do_on": "2026-12-07", "do_at": "10:00",
            "subtasks": {"total": 2, "done": 1}, "checklist": {"total": 3, "done": 0},
        });
        let today = jiff::civil::date(2026, 12, 6);
        assert_eq!(
            row(st, &i, &names, today),
            [
                "PER-3",
                "○ Todo",
                "High",
                "Renew car registration  #errand @HomeStuff 1/2 ☑0/3 ~1h30 tomorrow 10:00 due Fri"
            ]
        );
        let title = |i: Value| row(st, &i, &names, today)[3].clone();
        let several = json!({"title": "Paint", "status": "todo", "estimate": 360,
                             "do_on": "2026-12-05", "do_until": "2026-12-08", "do_at": "10:00"});
        assert_eq!(title(several.clone()), "Paint  ~6h yesterday to Tue 10:00");
        let red = Style { on: true };
        let late = |today| row(red, &several, &names, today)[3].contains("\x1b[31m");
        assert!(
            !late(jiff::civil::date(2026, 12, 8)),
            "it's on its last day"
        );
        assert!(late(jiff::civil::date(2026, 12, 9)));
        assert!(
            detail(st, &several, None, &names, today).contains("do on yesterday to Tue at 10:00")
        );
        let i = |status: Value| json!({"title": "Paint", "status": status});
        assert_eq!(title(i(json!("backlog"))), "Paint  no plan");
        assert_eq!(title(i(json!("done"))), "Paint");
        assert_eq!(title(i(Value::Null)), "Paint", "a note needs none");
        let mut half = i(json!("todo"));
        half["estimate"] = json!(30);
        assert_eq!(title(half.clone()), "Paint  ~30m no day");
        half["parent_id"] = json!("a");
        assert_eq!(title(half), "Paint  ~30m", "nor does a subtask");
    }
}
