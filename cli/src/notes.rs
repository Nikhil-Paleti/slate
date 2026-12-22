//! `slate notes` and `slate note add`: the notes on a topic or an
//! area, for links, ideas and references that aren't work to do. A note
//! is a task of kind note, so the task commands work on it by its id:
//! `slate done PER-55`, `slate edit PER-55 --task`, `slate rm PER-55`.
//! Name the topic with -t (and --space to tell two apart) or the area
//! with -a.

use clap::{Args, Subcommand};
use serde_json::{Value, json};

use crate::out::{Done, Fail, Style};
use crate::resolve::{enc, need_space, pick_topic, topics};
use crate::{Ctx, areas};

/// Whose notes: a topic or an area.
#[derive(Debug, Args)]
pub struct Whose {
    /// A topic's name, or the start of it.
    #[arg(
        short,
        long,
        alias = "project",
        short_alias = 'p',
        conflicts_with = "area",
        required_unless_present = "area"
    )]
    topic: Option<String>,
    /// The space the topic is in, to tell two apart; for an area, the
    /// space a new note goes in.
    #[arg(short, long)]
    space: Option<String>,
    /// An area's name, or the start of it.
    #[arg(short, long, alias = "interest", short_alias = 'i')]
    area: Option<String>,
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

/// A topic or area, found, with its notes.
pub struct Owner {
    /// What the API calls it: "project" (a topic) or "interest" (an area).
    pub kind: &'static str,
    pub id: String,
    pub name: String,
    /// Where a new note goes: the topic's space, or the area's first.
    pub space_id: Option<String>,
    pub notes: Vec<Value>,
}

/// The notes on a topic or an area, in their order, done ones too. An
/// area's come with its topics' notes, each named by its topic, its own last.
pub fn notes_of(ctx: &Ctx, kind: &str, id: &str) -> Result<Vec<Value>, Fail> {
    let q = format!("kind=note&sort=manual&{kind}={}", enc(id));
    let found = ctx.api.get(&format!("/api/tasks?{q}"))?;
    let mut notes = found["tasks"].as_array().cloned().unwrap_or_default();
    if kind == "interest" && notes.iter().any(|n| n["project_id"].is_string()) {
        let topics = topics(ctx, None)?;
        let place = |n: &Value| topics.iter().position(|t| t["id"] == n["project_id"]);
        for n in &mut notes {
            if let Some(at) = place(n) {
                n["topic"] = topics[at]["name"].clone();
            }
        }
        notes.sort_by_key(|n| place(n).unwrap_or(topics.len()));
    }
    Ok(notes)
}

/// Finds the topic or area and reads its notes.
pub fn owner(ctx: &Ctx, whose: &Whose) -> Result<Owner, Fail> {
    let (kind, id) = match (&whose.topic, &whose.area) {
        (Some(name), _) => {
            let space = match &whose.space {
                Some(s) => Some(need_space(ctx, Some(s))?),
                None => None,
            };
            let list = topics(ctx, space.as_ref().and_then(|s| s["id"].as_str()))?;
            let p = pick_topic(&list, name)?;
            ("project", p["id"].as_str().unwrap_or_default().to_owned())
        }
        (None, Some(name)) => {
            let list = areas::all(ctx)?;
            let i = areas::pick(&list, name)?;
            ("interest", i["id"].as_str().unwrap_or_default().to_owned())
        }
        (None, None) => return Err(Fail::new("name a topic with -t or an area with -a")),
    };
    let found = ctx.api.get(&format!("/api/{kind}s/{}", enc(&id)))?;
    let space_id = match kind {
        "project" => found["space_id"].as_str().map(str::to_owned),
        _ => match whose
            .space
            .as_deref()
            .or(found["spaces"][0].as_str())
            .or(ctx.config.space.as_deref())
        {
            Some(s) => need_space(ctx, Some(s))?["id"].as_str().map(str::to_owned),
            None => None,
        },
    };
    Ok(Owner {
        kind,
        name: found["name"].as_str().unwrap_or_default().to_owned(),
        space_id,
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
    let done = |n: &Value| matches!(n["status"].as_str(), Some("done" | "canceled"));
    let open = notes.iter().filter(|n| !done(n)).count();
    let width = notes
        .iter()
        .filter_map(|n| n["identifier"].as_str())
        .map(str::len)
        .max()
        .unwrap_or(0);
    let mut out = st.bold(&format!("Notes {open} open"));
    for note in notes {
        let title = note["title"].as_str().unwrap_or_default();
        let mut line = if done(note) {
            format!("{} {}", st.green("✓"), st.dim(title))
        } else {
            format!("○ {title}")
        };
        if let Some(url) = link(note).filter(|u| *u != title) {
            line.push_str(&format!("  {}", st.cyan(url)));
        }
        if let Some(topic) = note["topic"].as_str() {
            line.push_str(&format!("  {}", st.dim(&format!("in {topic}"))));
        }
        let id = note["identifier"].as_str().unwrap_or_default();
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
                if owner.kind == "project" { "t" } else { "a" },
                owner.name
            )
        } else {
            format!("{head}\n{}", text(st, &owner.notes))
        }
    });
}

/// `slate notes -t launch`.
pub fn list(ctx: &Ctx, whose: Whose) -> Done {
    print(ctx, &owner(ctx, &whose)?);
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
            let Some(space_id) = &owner.space_id else {
                return Err(Fail::new(
                    "which space? this area is in none yet; pass --space PER",
                ));
            };
            for t in texts {
                let mut body = json!({
                    "space_id": space_id,
                    "kind": "note",
                    "title": t,
                    format!("{}_id", owner.kind): owner.id,
                });
                if let Some(u) = &url {
                    body["description"] = json!(u.trim());
                }
                ctx.api.post("/api/tasks", &body)?;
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
            json!({"identifier": "PER-55", "title": "Brand kit", "description": "https://example.com/kit", "status": "todo"}),
            json!({"identifier": "PER-9", "title": "Press list", "description": "call them", "status": "done"}),
        ];
        assert_eq!(
            text(st, &notes),
            "Notes 1 open\n  PER-55 ○ Brand kit  https://example.com/kit\n  PER-9  ✓ Press list"
        );
    }
}
