//! How tasks and notes are connected: `slate link 7k3m blocks q4vn`, `slate
//! unlink 7k3m q4vn`, `--related` and `--blocked-by`, and the Links part of
//! `slate show`.

use clap::Args;
use serde_json::{Value, json};

use crate::Ctx;
use crate::out::{Done, Fail, Style, table};
use crate::resolve::enc;
use crate::tasks::get;
use crate::view;

/// A kind of link, and whether the second task is the one it starts from.
struct Kind {
    kind: &'static str,
    turned: bool,
}

/// The kinds a link can be, with the words people type for them. `source`
/// is one from before, and is related now.
fn kind(word: &str) -> Result<Kind, Fail> {
    let (kind, turned) = match word.to_lowercase().replace(['_', ' '], "-").as_str() {
        "blocks" | "block" => ("blocks", false),
        "blocked-by" | "blocked" => ("blocks", true),
        "relates" | "relates-to" | "related" | "related-to" | "relate" => ("relates", false),
        "source" | "source-of" | "led-to" => ("relates", false),
        _ => {
            return Err(Fail::new(format!(
                "no link kind {word:?}: use related, blocks or blocked-by"
            )));
        }
    };
    Ok(Kind { kind, turned })
}

/// How a link reads from one task's side, from the server's `role`.
fn words(role: &str) -> &'static str {
    match role {
        "blocks" => "blocks",
        "blocked_by" => "blocked by",
        _ => "related to",
    }
}

/// What a new or changed task is connected to.
#[derive(Debug, Args)]
pub struct Connect {
    /// A task or note this is related to (7k3m); repeat for more.
    #[arg(long, value_name = "TASK")]
    related: Vec<String>,

    /// A task that has to be done first (7k3m); repeat for more.
    #[arg(long, value_name = "TASK")]
    blocked_by: Vec<String>,

    /// From when there were subtasks. It relates the two now.
    #[arg(long, value_name = "TASK", hide = true)]
    parent: Option<String>,
}

/// [`Connect`] with its tasks looked up, so a wrong one fails before
/// anything is saved.
pub struct Found {
    links: Vec<(Value, &'static str)>,
    /// The task given as `--parent`.
    pub parent: Option<Value>,
}

impl Connect {
    pub fn find(&self, ctx: &Ctx) -> Result<Found, Fail> {
        let gone = |p: &str| matches!(p.trim().to_lowercase().as_str(), "none" | "no" | "-");
        let parent = match self.parent.as_deref() {
            Some(p) if gone(p) => {
                return Err("there are no subtasks now; slate unlink takes a link away".into());
            }
            p => p.map(|p| get(ctx, p)).transpose()?,
        };
        let mut links: Vec<_> = parent.iter().map(|p| (p.clone(), "relates")).collect();
        for (keys, kind) in [(&self.related, "relates"), (&self.blocked_by, "blocks")] {
            for key in keys {
                links.push((get(ctx, key)?, kind));
            }
        }
        Ok(Found { links, parent })
    }
}

impl Found {
    pub fn is_empty(&self) -> bool {
        self.links.is_empty()
    }

    /// Fails when it would connect `task` to itself.
    pub fn check(&self, task: &str) -> Result<(), Fail> {
        match self.links.iter().any(|(other, _)| id(other) == task) {
            true => Err("a link joins two different tasks".into()),
            false => Ok(()),
        }
    }

    /// Connects `task` to each.
    pub fn save(&self, ctx: &Ctx, task: &str) -> Result<(), Fail> {
        for (other, kind) in &self.links {
            let body = json!({ "from": id(other), "to": task, "kind": kind });
            ctx.api.post("/api/v2/links", &body)?;
        }
        Ok(())
    }

    /// What follows the task's row: a line for each it's connected to now.
    pub fn text(&self) -> String {
        self.links
            .iter()
            .map(|(other, kind)| {
                let title = other["title"].as_str().unwrap_or("");
                let how = match *kind {
                    "blocks" => "Blocked by",
                    _ => "Related to",
                };
                format!("\n{how} {} {title}", key(other))
            })
            .collect()
    }
}

fn key(task: &Value) -> &str {
    task["short_id"].as_str().unwrap_or("?")
}

fn id(task: &Value) -> &str {
    task["id"].as_str().unwrap_or_default()
}

/// `slate link 7k3m blocks q4vn`.
pub fn link(ctx: &Ctx, one: &str, how: &str, other: &str) -> Done {
    let Kind { kind, turned } = kind(how)?;
    let (a, b) = (get(ctx, one)?, get(ctx, other)?);
    let (from, to) = if turned { (&b, &a) } else { (&a, &b) };
    let link = ctx.api.post(
        "/api/v2/links",
        &json!({ "from": id(from), "to": id(to), "kind": kind }),
    )?;
    let says = match (kind, turned) {
        ("blocks", false) => "blocks",
        ("blocks", true) => "is blocked by",
        _ => "is related to",
    };
    ctx.out.show(&link, || {
        let title = b["title"].as_str().unwrap_or("");
        format!("{} {says} {} {title}", key(&a), key(&b))
    });
    Ok(())
}

/// `slate unlink 7k3m q4vn`: takes the link between two tasks away, or
/// only one of that kind.
pub fn unlink(ctx: &Ctx, one: &str, other: &str, how: Option<&str>) -> Done {
    let only = how.map(kind).transpose()?;
    let (a, b) = (get(ctx, one)?, get(ctx, other)?);
    let ids: Vec<String> = a["links"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|l| l["task"]["id"] == b["id"])
        .filter(|l| only.as_ref().is_none_or(|k| l["kind"] == k.kind))
        .filter_map(|l| l["id"].as_str().map(str::to_owned))
        .collect();
    let (a, b) = (key(&a), key(&b));
    if ids.is_empty() {
        return Err(Fail::new(format!("no link between {a} and {b}")));
    }
    for link in &ids {
        ctx.api.delete(&format!("/api/v2/links/{}", enc(link)))?;
    }
    ctx.out.show(&json!({ "removed": ids }), || {
        format!("Removed the link between {a} and {b}")
    });
    Ok(())
}

/// The Links part of `slate show`: what's in its way, what it's in the way
/// of, then what it's related to.
pub fn text(st: Style, links: &[Value]) -> String {
    let mut links: Vec<&Value> = links.iter().collect();
    links.sort_by_key(|l| match l["role"].as_str() {
        Some("blocked_by") => 0,
        Some("blocks") => 1,
        _ => 2,
    });
    let rows: Vec<Vec<String>> = links
        .iter()
        .map(|l| {
            let other = &l["task"];
            vec![
                format!("  {}", st.dim(words(l["role"].as_str().unwrap_or("")))),
                key(other).to_owned(),
                view::status_cell(st, other["status"].as_str()),
                other["title"].as_str().unwrap_or("").to_owned(),
            ]
        })
        .collect();
    format!("{}\n{}", st.bold("Links"), table(&rows))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_people_type() {
        let is = |word: &str| kind(word).ok().map(|k| (k.kind, k.turned));
        assert_eq!(is("Blocks"), Some(("blocks", false)));
        assert_eq!(is("blocked by"), Some(("blocks", true)));
        assert_eq!(is("relates to"), Some(("relates", false)));
        assert_eq!(is("led_to"), Some(("relates", false)));
        assert_eq!(is("parent"), None);
    }

    #[test]
    fn the_links_part() {
        let st = Style { on: false };
        let links = [
            json!({"role": "relates", "task": {"short_id": "PER-25", "title": "Paint swatches", "status": null}}),
            json!({"role": "blocked_by", "task": {"short_id": "PER-9", "title": "Sand the doors", "status": "todo"}}),
        ];
        let out = text(st, &links);
        let rows: Vec<Vec<&str>> = out
            .lines()
            .map(|l| l.split_whitespace().collect())
            .collect();
        assert_eq!(rows[0], ["Links"]);
        assert_eq!(rows[1][..3], ["blocked", "by", "PER-9"], "{out}");
        assert!(out.lines().nth(1).unwrap().contains("Todo"), "{out}");
        assert_eq!(rows[2][..3], ["related", "to", "PER-25"], "{out}");
    }
}
