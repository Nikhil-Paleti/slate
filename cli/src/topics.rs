//! `slate topics` and `slate topic add|edit|close|reopen|show`.

use clap::{Args, Subcommand};
use serde_json::{Map, Value, json};

use crate::out::{Done, Fail, Style, table};
use crate::resolve::{self, enc};
use crate::{Ctx, order};

const STATUSES: &[&str] = &["planned", "active", "paused", "done", "canceled"];

fn topic_status(word: &str) -> Result<&'static str, Fail> {
    let w = word.trim().to_ascii_lowercase();
    let w = match w.as_str() {
        "cancelled" => "canceled",
        "complete" | "completed" => "done",
        "on_hold" | "hold" => "paused",
        w => w,
    };
    STATUSES.iter().find(|s| **s == w).copied().ok_or_else(|| {
        Fail::new(format!(
            "unknown topic status {word:?}; use {}",
            STATUSES.join(", ")
        ))
    })
}

#[derive(Debug, Args)]
pub struct ListArgs {
    /// Closed topics too.
    #[arg(short, long, alias = "with-archived", conflicts_with = "closed")]
    all: bool,

    /// Only closed topics (closed themselves or with their spaces).
    #[arg(long, alias = "archived")]
    closed: bool,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Make a topic.
    Add {
        /// Its name.
        name: String,
        /// planned, active (default), paused, done or canceled.
        #[arg(long)]
        status: Option<String>,
        /// Description, in markdown.
        #[arg(short, long)]
        description: Option<String>,
        /// The space it's in (see slate spaces); repeat for more, the main
        /// one first.
        #[arg(short, long, required = true, aliases = ["area", "interest"], short_aliases = ['a', 'i'])]
        space: Vec<String>,
    },
    /// Change a topic.
    Edit {
        /// Its name, or the start of it.
        topic: String,
        /// New name.
        #[arg(long)]
        name: Option<String>,
        /// planned, active, paused, done or canceled.
        #[arg(long)]
        status: Option<String>,
        /// New description, in markdown.
        #[arg(short, long)]
        description: Option<String>,
        #[command(flatten)]
        spaces: crate::spaces::Change,
    },
    /// Close a topic you're done with: it leaves lists with everything in
    /// it, which stays as it is, editable and searchable.
    #[command(alias = "archive")]
    Close {
        /// Its name, or the start of it.
        topic: String,
    },
    /// Reopen a closed topic, with what it took along. Adding a task to
    /// one reopens it too.
    #[command(alias = "unarchive")]
    Reopen {
        /// Its name, or the start of it.
        topic: String,
    },
    /// Turn a topic into a space: its tasks, notes and canvas move there,
    /// and the topic goes.
    MakeSpace {
        /// Its name, or the start of it.
        topic: String,
    },
    /// Show a topic: status, progress, description and notes.
    Show {
        /// Its name, or the start of it.
        topic: String,
    },
}

/// `3/7 ███░░░░ 43%`
fn progress(st: Style, p: &Value) -> String {
    let done = p["done"].as_u64().unwrap_or(0);
    let total = p["total"].as_u64().unwrap_or(0);
    if total == 0 {
        return st.dim("no tasks");
    }
    let width = 10;
    let full = (done * width).div_ceil(total).min(width) as usize;
    let bar = format!("{}{}", "█".repeat(full), "░".repeat(width as usize - full));
    format!("{done}/{total} {} {}%", st.green(&bar), done * 100 / total)
}

fn status_cell(st: Style, s: &str) -> String {
    match s {
        "active" => st.blue(s),
        "done" => st.green(s),
        "paused" => st.yellow(s),
        "canceled" | "planned" => st.dim(s),
        _ => s.to_owned(),
    }
}

fn closed(topic: &Value) -> bool {
    topic["closed"].as_bool() == Some(true)
}

pub fn list(ctx: &Ctx, a: ListArgs) -> Done {
    let mut topics = resolve::topics(ctx)?;
    if !a.all {
        topics.retain(|p| closed(p) == a.closed);
    }
    let st = ctx.style;
    let found = json!({ "topics": topics });
    ctx.out.show(&found, || {
        if topics.is_empty() {
            return "No topics.".into();
        }
        let rows: Vec<Vec<String>> = topics
            .iter()
            .map(|p| {
                // One closed with its space, or before closing meant done, is still
                // open by its status.
                let status = p["status"].as_str().unwrap_or_default();
                let status = match (closed(p), status) {
                    (true, "planned" | "active" | "paused") => st.dim("closed"),
                    _ => status_cell(st, status),
                };
                vec![
                    st.bold(p["name"].as_str().unwrap_or_default()),
                    status,
                    progress(st, &p["progress"]),
                ]
            })
            .collect();
        table(&rows)
    });
    Ok(())
}

pub fn run(ctx: &Ctx, cmd: Command) -> Done {
    match cmd {
        Command::Add {
            name,
            status,
            description,
            space,
        } => add(ctx, &name, status.as_deref(), description, &space),
        Command::Edit {
            topic,
            name,
            status,
            description,
            spaces,
        } => edit(ctx, &topic, name, status.as_deref(), description, &spaces),
        Command::Show { topic } => show(ctx, &topic),
        Command::Close { topic } => close(ctx, &topic, true),
        Command::Reopen { topic } => close(ctx, &topic, false),
        Command::MakeSpace { topic } => make_space(ctx, &topic),
    }
}

/// `slate topic make-space`. The server moves it all in one write.
fn make_space(ctx: &Ctx, topic: &str) -> Done {
    let topics = resolve::topics(ctx)?;
    let found = resolve::pick_topic(&topics, topic)?;
    let made = ctx
        .api
        .tool("make_space_from_topic", &json!({ "topic": found["id"] }))?;
    let name = ctx.style.bold(found["name"].as_str().unwrap_or_default());
    ctx.out
        .show(&made, || format!("{name} is a space now, not a topic"));
    Ok(())
}

fn close(ctx: &Ctx, topic: &str, close: bool) -> Done {
    let topics = resolve::topics(ctx)?;
    let found = resolve::pick_topic(&topics, topic)?;
    let id = found["id"].as_str().unwrap_or_default();
    let updated = ctx.api.patch(
        &format!("/api/v2/topics/{}", enc(id)),
        &json!({ "closed": close }),
    )?;
    let st = ctx.style;
    ctx.out.show(&updated, || {
        let name = st.bold(updated["name"].as_str().unwrap_or_default());
        if close {
            format!("Closed topic {name} and what's in it")
        } else {
            format!("Reopened topic {name}")
        }
    });
    Ok(())
}

fn show(ctx: &Ctx, topic: &str) -> Done {
    let topics = resolve::topics(ctx)?;
    let found = resolve::pick_topic(&topics, topic)?;
    let id = found["id"].as_str().unwrap_or_default();
    let mut p = ctx.api.get(&format!("/api/v2/topics/{}", enc(id)))?;
    let notes = crate::notes::notes_of(ctx, "topic", id)?;
    p["note_list"] = serde_json::json!(notes);
    let st = ctx.style;
    ctx.out.show(&p, || {
        let mut out = format!(
            "{}  {}  {}",
            st.bold(p["name"].as_str().unwrap_or_default()),
            status_cell(st, p["status"].as_str().unwrap_or_default()),
            progress(st, &p["progress"])
        );
        if let Some(d) = p["description"]
            .as_str()
            .map(str::trim)
            .filter(|d| !d.is_empty())
        {
            out.push_str(&format!("\n\n{d}"));
        }
        if !notes.is_empty() {
            out.push_str(&format!("\n\n{}", crate::notes::text(st, &notes)));
        }
        out
    });
    Ok(())
}

fn add(
    ctx: &Ctx,
    name: &str,
    status: Option<&str>,
    description: Option<String>,
    space: &[String],
) -> Done {
    let name = name.trim();
    if name.is_empty() {
        return Err("the topic needs a name".into());
    }
    let existing = resolve::topics(ctx)?;
    if existing.iter().any(|p| {
        p["name"]
            .as_str()
            .is_some_and(|n| n.eq_ignore_ascii_case(name))
    }) {
        return Err(Fail::new(format!("there's already a topic {name:?}")));
    }
    let last = existing
        .iter()
        .filter_map(|p| p["position"].as_str())
        .max()
        .unwrap_or("");
    let mut body = json!({
        "name": name,
        "status": status.map(topic_status).transpose()?.unwrap_or("active"),
        "position": order::after(last).unwrap_or_default(),
        "spaces": crate::spaces::ids(ctx, space)?,
    });
    if let Some(d) = description {
        body["description"] = json!(d);
    }
    let made = ctx.api.post("/api/v2/topics", &body)?;
    let st = ctx.style;
    ctx.out
        .show(&made, || format!("Added topic {}", st.bold(name)));
    Ok(())
}

fn edit(
    ctx: &Ctx,
    topic: &str,
    name: Option<String>,
    status: Option<&str>,
    description: Option<String>,
    spaces: &crate::spaces::Change,
) -> Done {
    let topics = resolve::topics(ctx)?;
    let found = resolve::pick_topic(&topics, topic)?;
    let mut body = Map::new();
    if let Some(n) = name {
        if n.trim().is_empty() {
            return Err("the name can't be empty".into());
        }
        body.insert("name".into(), json!(n.trim()));
    }
    if let Some(s) = status {
        body.insert("status".into(), json!(topic_status(s)?));
    }
    if let Some(d) = description {
        body.insert("description".into(), json!(d));
    }
    if let Some(list) = spaces.apply(ctx, found)? {
        body.insert("spaces".into(), list);
    }
    if body.is_empty() {
        return Err(
            "nothing to change; pass --name, --status, -d, -s, --add-space or --remove-space"
                .into(),
        );
    }
    let id = found["id"].as_str().unwrap_or_default();
    let updated = ctx
        .api
        .patch(&format!("/api/v2/topics/{}", enc(id)), &Value::Object(body))?;
    let st = ctx.style;
    ctx.out.show(&updated, || {
        format!(
            "Updated topic {}  {}",
            st.bold(updated["name"].as_str().unwrap_or_default()),
            status_cell(st, updated["status"].as_str().unwrap_or_default())
        )
    });
    Ok(())
}
