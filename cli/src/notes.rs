//! `slate notes` and `slate note add|done|undo|pin|unpin|edit|rm|task`:
//! notes on a project or an interest, for links, ideas and references that
//! aren't tasks. Name the project with -p (and --space to tell two apart)
//! or the interest with -i. Notes are named by their number in the list (1
//! is the first) or by their text.

use clap::{Args, Subcommand};
use serde_json::{Value, json};

use crate::out::{Done, Fail, Style};
use crate::resolve::{enc, need_space, pick_project, projects};
use crate::{Ctx, interests};

/// Whose notes: a project or an interest.
#[derive(Debug, Args)]
pub struct Whose {
    /// A project's name, or the start of it.
    #[arg(
        short,
        long,
        conflicts_with = "interest",
        required_unless_present = "interest"
    )]
    project: Option<String>,
    /// The space the project is in, to tell two apart.
    #[arg(short, long, requires = "project")]
    space: Option<String>,
    /// An interest's name, or the start of it.
    #[arg(short, long)]
    interest: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Add notes at the end, one per argument:
    /// slate note add -i blender 'Donut tutorial' --url https://…
    Add {
        #[command(flatten)]
        whose: Whose,
        /// One note per argument.
        #[arg(required = true)]
        notes: Vec<String>,
        /// A link for the note (one note only).
        #[arg(short, long)]
        url: Option<String>,
        /// Pin the notes to the top.
        #[arg(long)]
        pin: bool,
    },
    /// Tick notes off: slate note done -p launch 1 3, or by text: kit
    Done(Picked),
    /// Untick notes.
    Undo(Picked),
    /// Pin notes to the top.
    Pin(Picked),
    /// Unpin notes.
    Unpin(Picked),
    /// Change a note's text or link: slate note edit -p launch 2 'Press kit'
    Edit {
        #[command(flatten)]
        whose: Whose,
        /// The note's number or text.
        note: String,
        /// The new text.
        text: Option<String>,
        /// The new link; '' takes it off.
        #[arg(short, long)]
        url: Option<String>,
    },
    /// Take notes off the list.
    #[command(visible_alias = "delete")]
    Rm(Picked),
    /// Make a note a task, in the backlog, and take the note off the list:
    /// slate note task -i blender 1
    Task {
        #[command(flatten)]
        whose: Whose,
        /// The note's number or text.
        note: String,
        /// The space for an interest's note, when the interest is in more
        /// than one.
        #[arg(long = "in", value_name = "SPACE")]
        in_space: Option<String>,
    },
}

#[derive(Debug, Args)]
pub struct Picked {
    #[command(flatten)]
    whose: Whose,
    /// Note numbers (1 is the first) or texts.
    #[arg(required = true)]
    notes: Vec<String>,
}

/// A project or interest, found, with its notes.
pub struct Owner {
    /// "project" or "interest".
    pub kind: &'static str,
    pub id: String,
    pub name: String,
    pub notes: Vec<Value>,
}

impl Owner {
    /// Where its notes are added.
    pub fn path(&self) -> String {
        format!("/api/{}s/{}/notes", self.kind, enc(&self.id))
    }
}

/// Finds the project or interest and reads its notes.
pub fn owner(ctx: &Ctx, whose: &Whose) -> Result<Owner, Fail> {
    let (kind, id) = match (&whose.project, &whose.interest) {
        (Some(name), _) => {
            let space = match &whose.space {
                Some(s) => Some(need_space(ctx, Some(s))?),
                None => None,
            };
            let list = projects(ctx, space.as_ref().and_then(|s| s["id"].as_str()))?;
            let p = pick_project(&list, name)?;
            ("project", p["id"].as_str().unwrap_or_default().to_owned())
        }
        (None, Some(name)) => {
            let list = interests::all(ctx)?;
            let i = interests::pick(&list, name)?;
            ("interest", i["id"].as_str().unwrap_or_default().to_owned())
        }
        (None, None) => return Err(Fail::new("name a project with -p or an interest with -i")),
    };
    let found = ctx.api.get(&format!("/api/{kind}s/{}", enc(&id)))?;
    Ok(Owner {
        kind,
        id,
        name: found["name"].as_str().unwrap_or_default().to_owned(),
        notes: found["note_list"].as_array().cloned().unwrap_or_default(),
    })
}

/// The notes as text, numbered, for `slate notes` and `show`.
pub fn text(st: Style, notes: &[Value]) -> String {
    let open = notes.iter().filter(|n| n["done"] != true).count();
    let width = notes.len().to_string().len();
    let mut out = st.bold(&format!("Notes {open} open"));
    for (n, note) in notes.iter().enumerate() {
        let text = note["text"].as_str().unwrap_or_default();
        let mut line = if note["done"] == true {
            format!("{} {}", st.green("✓"), st.dim(text))
        } else {
            format!("○ {text}")
        };
        if note["pinned"] == true {
            line.push_str(&st.dim(" · pinned"));
        }
        if let Some(url) = note["url"].as_str().filter(|u| !u.is_empty()) {
            line.push_str(&format!("  {}", st.cyan(url)));
        }
        out.push_str(&format!("\n  {:>width$} {line}", n + 1));
    }
    out
}

/// The notes in `--json`: whose they are, and the notes numbered from 1.
fn as_json(owner: &Owner) -> Value {
    let notes: Vec<Value> = owner
        .notes
        .iter()
        .enumerate()
        .map(|(n, note)| {
            let mut note = note.clone();
            note["n"] = json!(n + 1);
            note
        })
        .collect();
    json!({ owner.kind: owner.name, "notes": notes })
}

pub fn print(ctx: &Ctx, owner: &Owner) {
    let st = ctx.style;
    ctx.out.show(&as_json(owner), || {
        let head = st.bold(&owner.name);
        if owner.notes.is_empty() {
            format!(
                "{head}\nNo notes yet: slate note add -{} {:?} <notes>",
                &owner.kind[..1],
                owner.name
            )
        } else {
            format!("{head}\n{}", text(st, &owner.notes))
        }
    });
}

/// `slate notes -p launch`.
pub fn list(ctx: &Ctx, whose: Whose) -> Done {
    print(ctx, &owner(ctx, &whose)?);
    Ok(())
}

/// The note `given` names: its number, its exact text, or the one note
/// with it in its text.
fn pick<'a>(notes: &'a [Value], given: &str) -> Result<&'a Value, Fail> {
    crate::pick::by_number_or_text(
        notes,
        given,
        crate::pick::Words {
            one: "note",
            all: "the notes are",
            none: "there are no notes yet",
        },
    )
}

fn note_path(note: &Value) -> String {
    format!(
        "/api/notes/{}",
        enc(note["id"].as_str().unwrap_or_default())
    )
}

/// Finds every note before changing any, so a typo changes nothing.
fn picked(owner: &Owner, given: &[String]) -> Result<Vec<String>, Fail> {
    given
        .iter()
        .map(|g| pick(&owner.notes, g).map(note_path))
        .collect()
}

/// Sets one field on each picked note, then prints the list.
fn set(ctx: &Ctx, p: Picked, field: &str, value: bool) -> Done {
    let owner = owner(ctx, &p.whose)?;
    for path in picked(&owner, &p.notes)? {
        ctx.api.patch(&path, &json!({ field: value }))?;
    }
    print(ctx, &crate::notes::owner(ctx, &p.whose)?);
    Ok(())
}

pub fn run(ctx: &Ctx, c: Command) -> Done {
    match c {
        Command::Done(p) => set(ctx, p, "done", true),
        Command::Undo(p) => set(ctx, p, "done", false),
        Command::Pin(p) => set(ctx, p, "pinned", true),
        Command::Unpin(p) => set(ctx, p, "pinned", false),
        Command::Rm(p) => {
            let owner = owner(ctx, &p.whose)?;
            for path in picked(&owner, &p.notes)? {
                ctx.api.delete(&path)?;
            }
            print(ctx, &crate::notes::owner(ctx, &p.whose)?);
            Ok(())
        }
        Command::Edit {
            whose,
            note,
            text,
            url,
        } => {
            let mut body = json!({});
            if let Some(t) = text {
                let t = t.trim();
                if t.is_empty() {
                    return Err(Fail::new("a note needs some text"));
                }
                body["text"] = json!(t);
            }
            if let Some(u) = url {
                body["url"] = json!(u.trim());
            }
            if body == json!({}) {
                return Err(Fail::new("give the new text, or a link with --url"));
            }
            let owner = owner(ctx, &whose)?;
            let path = note_path(pick(&owner.notes, &note)?);
            ctx.api.patch(&path, &body)?;
            print(ctx, &crate::notes::owner(ctx, &whose)?);
            Ok(())
        }
        Command::Task {
            whose,
            note,
            in_space,
        } => {
            let owner = owner(ctx, &whose)?;
            let mut body = json!({});
            if let Some(name) = &in_space {
                body["space_id"] = need_space(ctx, Some(name))?["id"].clone();
            }
            let path = format!("{}/task", note_path(pick(&owner.notes, &note)?));
            let task = ctx.api.post(&path, &body)?;
            let st = ctx.style;
            ctx.out.show(&task, || {
                format!(
                    "{}  {}\nIn the backlog; the note is off {}'s list.",
                    st.bold(task["identifier"].as_str().unwrap_or_default()),
                    task["title"].as_str().unwrap_or_default(),
                    owner.name
                )
            });
            Ok(())
        }
        Command::Add {
            whose,
            notes,
            url,
            pin,
        } => {
            let texts: Vec<String> = notes.iter().map(|t| t.trim().to_owned()).collect();
            if texts.iter().any(String::is_empty) {
                return Err(Fail::new("a note needs some text"));
            }
            if url.is_some() && texts.len() > 1 {
                return Err(Fail::new("--url goes with one note at a time"));
            }
            let owner = owner(ctx, &whose)?;
            for t in texts {
                let mut body = json!({ "text": t, "pinned": pin });
                if let Some(u) = &url {
                    body["url"] = json!(u.trim());
                }
                ctx.api.post(&owner.path(), &body)?;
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
            json!({"text": "Brand kit", "url": "https://example.com/kit", "pinned": true, "done": false}),
            json!({"text": "Press list", "url": "", "pinned": false, "done": true}),
        ];
        assert_eq!(
            text(st, &notes),
            "Notes 1 open\n  1 ○ Brand kit · pinned  https://example.com/kit\n  2 ✓ Press list"
        );
    }
}
