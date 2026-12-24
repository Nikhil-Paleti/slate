//! `slate notes` and `slate note add`: the notes on a topic or an
//! space, for links, ideas and references that aren't work to do. A note
//! is a task with no status, so the task commands work on it by its id:
//! `slate archive 7k3m`, `slate edit 7k3m --status todo -e 1h --on fri`.
//! Name the topic with -t or the space with -s; `slate notes` alone shows
//! every note, in the Notes page's order.

use clap::{Args, Subcommand};
use serde_json::{Value, json};

use crate::out::{Done, Fail, Style};
use crate::resolve::{enc, pick_topic, topics};
use crate::{Ctx, spaces};

/// Whose notes: a topic or a space. `slate notes` with neither shows them
/// all; `slate note add` needs one.
#[derive(Debug, Args)]
pub struct Whose {
    /// A topic's name, or the start of it.
    #[arg(
        short,
        long,
        alias = "project",
        short_alias = 'p',
        conflicts_with = "space"
    )]
    topic: Option<String>,
    /// A space's name, or the start of it.
    #[arg(short, long, aliases = ["area", "interest"], short_aliases = ['a', 'i'])]
    space: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Add notes, one per argument:
    /// slate note add -a blender 'Donut tutorial' --url https://…
    Add {
        #[command(flatten)]
        whose: Whose,
        /// One note per argument.
        #[arg(required = true)]
        notes: Vec<String>,
        /// A link for the note (one note only); it goes in the description.
        #[arg(short, long)]
        url: Option<String>,
    },
}

/// A topic or space, found, with its notes.
pub struct Owner {
    /// "topic" or "space".
    pub kind: &'static str,
    pub id: String,
    pub name: String,
    pub notes: Vec<Value>,
}

/// The notes on a topic or a space, in their order. A space's come with its
/// topics' notes, each named by its topic, its own last.
pub fn notes_of(ctx: &Ctx, kind: &str, id: &str) -> Result<Vec<Value>, Fail> {
    let q = format!("notes=only&sort=manual&{kind}={}", enc(id));
    let found = ctx.api.get(&format!("/api/v2/tasks?{q}"))?;
    let mut notes = found["tasks"].as_array().cloned().unwrap_or_default();
    if kind == "space" && notes.iter().any(|n| n["topic_id"].is_string()) {
        let topics = topics(ctx)?;
        let place = |n: &Value| topics.iter().position(|t| t["id"] == n["topic_id"]);
        for n in &mut notes {
            if let Some(at) = place(n) {
                n["topic"] = topics[at]["name"].clone();
            }
        }
        notes.sort_by_key(|n| place(n).unwrap_or(topics.len()));
    }
    Ok(notes)
}

/// Finds the topic or space and reads its notes.
pub fn owner(ctx: &Ctx, whose: &Whose) -> Result<Owner, Fail> {
    let (kind, id) = match (&whose.topic, &whose.space) {
        (Some(name), _) => {
            let list = topics(ctx)?;
            let p = pick_topic(&list, name)?;
            ("topic", p["id"].as_str().unwrap_or_default().to_owned())
        }
        (None, Some(name)) => {
            let list = spaces::all(ctx)?;
            let i = spaces::pick(&list, name)?;
            ("space", i["id"].as_str().unwrap_or_default().to_owned())
        }
        (None, None) => return Err(Fail::new("name a topic with -t or a space with -s")),
    };
    let found = ctx.api.get(&format!("/api/v2/{kind}s/{}", enc(&id)))?;
    Ok(Owner {
        kind,
        name: found["name"].as_str().unwrap_or_default().to_owned(),
        notes: notes_of(ctx, kind, &id)?,
        id,
    })
}

/// The note's link: its description, when that is one link.
fn link(note: &Value) -> Option<&str> {
    let d = note["description"].as_str()?.trim();
    let one_link =
        (d.starts_with("http://") || d.starts_with("https://")) && !d.contains(char::is_whitespace);
    one_link.then_some(d)
}

/// The notes as text, by id, for `slate notes` and `show`.
pub fn text(st: Style, notes: &[Value]) -> String {
    let width = notes
        .iter()
        .filter_map(|n| n["short_id"].as_str())
        .map(str::len)
        .max()
        .unwrap_or(0);
    let mut out = st.bold(&format!("Notes {}", notes.len()));
    for note in notes {
        let title = note["title"].as_str().unwrap_or_default();
        let mut line = title.to_owned();
        if let Some(url) = link(note).filter(|u| *u != title) {
            line.push_str(&format!("  {}", st.cyan(url)));
        }
        if let Some(topic) = note["topic"].as_str() {
            line.push_str(&format!("  {}", st.dim(&format!("in {topic}"))));
        }
        let id = note["short_id"].as_str().unwrap_or_default();
        out.push_str(&format!("\n  {:<width$} {line}", st.dim(id)));
    }
    out
}

pub fn print(ctx: &Ctx, owner: &Owner) {
    let st = ctx.style;
    let found = json!({ owner.kind: owner.name, "notes": owner.notes });
    ctx.out.show(&found, || {
        let head = st.bold(&owner.name);
        if owner.notes.is_empty() {
            format!(
                "{head}\nNo notes yet: slate note add -{} {:?} <notes>",
                if owner.kind == "topic" { "t" } else { "s" },
                owner.name
            )
        } else {
            format!("{head}\n{}", text(st, &owner.notes))
        }
    });
}

/// `slate notes -t launch`, or `slate notes` for all of them.
pub fn list(ctx: &Ctx, whose: Whose) -> Done {
    if whose.topic.is_none() && whose.space.is_none() {
        return all(ctx);
    }
    print(ctx, &owner(ctx, &whose)?);
    Ok(())
}

/// Every note that isn't archived, in the Notes page's order, each named by
/// its topic.
fn all(ctx: &Ctx) -> Done {
    let found = ctx.api.get("/api/v2/tasks?notes=only&sort=notes")?;
    let mut notes = found["tasks"].as_array().cloned().unwrap_or_default();
    if notes.iter().any(|n| n["topic_id"].is_string()) {
        let topics = topics(ctx)?;
        for n in &mut notes {
            if let Some(t) = topics.iter().find(|t| t["id"] == n["topic_id"]) {
                n["topic"] = t["name"].clone();
            }
        }
    }
    let st = ctx.style;
    ctx.out.show(&json!({ "notes": notes }), || {
        if notes.is_empty() {
            "No notes yet: slate note add -t <topic> <notes>".to_owned()
        } else {
            text(st, &notes)
        }
    });
    Ok(())
}

pub fn run(ctx: &Ctx, c: Command) -> Done {
    match c {
        Command::Add { whose, notes, url } => {
            let texts: Vec<String> = notes.iter().map(|t| t.trim().to_owned()).collect();
            if texts.iter().any(String::is_empty) {
                return Err(Fail::new("a note needs some text"));
            }
            if url.is_some() && texts.len() > 1 {
                return Err(Fail::new("--url goes with one note at a time"));
            }
            let owner = owner(ctx, &whose)?;
            for t in texts {
                let mut body = json!({
                    "status": null,
                    "title": t,
                    format!("{}_id", owner.kind): owner.id,
                });
                if let Some(u) = &url {
                    body["description"] = json!(u.trim());
                }
                ctx.api.post("/api/v2/tasks", &body)?;
            }
            print(ctx, &crate::notes::owner(ctx, &whose)?);
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text() {
        let st = Style { on: false };
        let notes = [
            json!({"short_id": "PER-55", "title": "Brand kit", "description": "https://example.com/kit", "status": null}),
            json!({"short_id": "PER-9", "title": "Press list", "description": "call them", "status": null}),
        ];
        assert_eq!(
            text(st, &notes),
            "Notes 2\n  PER-55 Brand kit  https://example.com/kit\n  PER-9  Press list"
        );
    }
}
