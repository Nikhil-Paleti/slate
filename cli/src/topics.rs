//! `slate topics` and `slate topic add|edit|close|reopen|rm|restore|show`.

use clap::{Args, Subcommand};
use serde_json::{Map, Value, json};

use crate::habits::{HUES, hue};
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
    /// Space key or name, or `all`. Default: the one from `slate use`, else all.
    #[arg(short, long)]
    space: Option<String>,

    /// Closed topics too.
    #[arg(short, long, alias = "with-archived", conflicts_with = "closed")]
    all: bool,

    /// Only closed topics (closed themselves or with their areas).
    #[arg(long, alias = "archived")]
    closed: bool,
}

#[derive(Debug, Args)]
pub struct EditArgs {
    /// Its name, or the start of it.
    topic: String,
    /// Look in this space only.
    #[arg(short, long)]
    space: Option<String>,
    /// New name.
    #[arg(long)]
    name: Option<String>,
    /// planned, active, paused, done or canceled.
    #[arg(long)]
    status: Option<String>,
    /// New description, in markdown.
    #[arg(short, long)]
    description: Option<String>,
    /// Its own color in the app, or none for its main area's.
    #[arg(long, value_parser = HUES)]
    color: Option<String>,
    /// Put it right before this topic in your order.
    #[arg(long, value_name = "TOPIC", conflicts_with = "after")]
    before: Option<String>,
    /// Put it right after this topic.
    #[arg(long, value_name = "TOPIC")]
    after: Option<String>,
    #[command(flatten)]
    areas: crate::areas::Change,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Make a topic.
    Add {
        /// Its name.
        name: String,
        /// Space key or name. Default: the one from `slate use`.
        #[arg(short, long)]
        space: Option<String>,
        /// planned, active (default), paused, done or canceled.
        #[arg(long)]
        status: Option<String>,
        /// Description, in markdown.
        #[arg(short, long)]
        description: Option<String>,
        /// The area it's in (see slate areas); repeat for more, the main
        /// one first.
        #[arg(short, long, required = true, alias = "interest", short_alias = 'i')]
        area: Vec<String>,
        /// Its own color in the app. Default: its main area's.
        #[arg(long, value_parser = HUES)]
        color: Option<String>,
    },
    /// Change a topic.
    Edit(EditArgs),
    /// Close a topic you're done with: it leaves lists with everything in
    /// it, which stays as it is, editable and searchable.
    #[command(alias = "archive")]
    Close {
        /// Its name, or the start of it.
        topic: String,
        /// Look in this space only.
        #[arg(short, long)]
        space: Option<String>,
    },
    /// Reopen a closed topic, with what it took along. Adding a task to
    /// one reopens it too.
    #[command(alias = "unarchive")]
    Reopen {
        /// Its name, or the start of it.
        topic: String,
        /// Look in this space only.
        #[arg(short, long)]
        space: Option<String>,
    },
    /// Delete a topic. Its tasks and notes stay, and restore brings it back.
    #[command(visible_alias = "delete")]
    Rm {
        /// Its name, or the start of it.
        topic: String,
        /// Look in this space only.
        #[arg(short, long)]
        space: Option<String>,
    },
    /// Bring a deleted topic back, with its tasks in it.
    Restore {
        /// Its whole name.
        topic: String,
        /// Look in this space only.
        #[arg(short, long)]
        space: Option<String>,
    },
    /// Show a topic: status, progress, description and notes.
    Show {
        /// Its name, or the start of it.
        topic: String,
        /// Look in this space only.
        #[arg(short, long)]
        space: Option<String>,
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
    let space = resolve::space(ctx, a.space.as_deref())?;
    let space_id = space.as_ref().and_then(|s| s["id"].as_str());
    let mut topics = resolve::topics(ctx, space_id)?;
    if !a.all {
        topics.retain(|p| closed(p) == a.closed);
    }
    let keys: Vec<(String, String)> = if space.is_none() {
        resolve::spaces(ctx)?
            .iter()
            .map(|s| {
                (
                    s["id"].as_str().unwrap_or_default().to_owned(),
                    s["key"].as_str().unwrap_or_default().to_owned(),
                )
            })
            .collect()
    } else {
        Vec::new()
    };
    let st = ctx.style;
    let found = json!({ "projects": topics });
    ctx.out.show(&found, || {
        if topics.is_empty() {
            return "No topics.".into();
        }
        let rows: Vec<Vec<String>> = topics
            .iter()
            .map(|p| {
                let mut row = Vec::new();
                if !keys.is_empty() {
                    let key = keys
                        .iter()
                        .find(|(id, _)| p["space_id"].as_str() == Some(id))
                        .map(|(_, k)| k.as_str())
                        .unwrap_or("");
                    row.push(st.dim(key));
                }
                row.push(st.bold(p["name"].as_str().unwrap_or_default()));
                // One closed with its area, or before closing meant done, is still
                // open by its status.
                let status = p["status"].as_str().unwrap_or_default();
                row.push(match (closed(p), status) {
                    (true, "planned" | "active" | "paused") => st.dim("closed"),
                    _ => status_cell(st, status),
                });
                row.push(progress(st, &p["progress"]));
                row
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
            space,
            status,
            description,
            area,
            color,
        } => add(
            ctx,
            &name,
            space.as_deref(),
            status.as_deref(),
            description,
            &area,
            color.as_deref(),
        ),
        Command::Edit(a) => edit(ctx, a),
        Command::Show { topic, space } => show(ctx, &topic, space.as_deref()),
        Command::Rm { topic, space } => rm(ctx, &topic, space.as_deref()),
        Command::Restore { topic, space } => restore(ctx, &topic, space.as_deref()),
        Command::Close { topic, space } => close(ctx, &topic, space.as_deref(), true),
        Command::Reopen { topic, space } => close(ctx, &topic, space.as_deref(), false),
    }
}

fn rm(ctx: &Ctx, topic: &str, space: Option<&str>) -> Done {
    let space = resolve::space(ctx, space)?;
    let topics = resolve::topics(ctx, space.as_ref().and_then(|s| s["id"].as_str()))?;
    let found = resolve::pick_topic(&topics, topic)?;
    let out = ctx
        .api
        .tool("delete_topic", &json!({ "topic": found["id"] }))?;
    let name = found["name"].as_str().unwrap_or_default();
    ctx.out.show(&out, || {
        format!("Deleted topic {name}. slate topic restore {name:?} brings it back.")
    });
    Ok(())
}

fn restore(ctx: &Ctx, topic: &str, space: Option<&str>) -> Done {
    let mut args = json!({ "topic": topic, "restore": true });
    if let Some(s) = resolve::space(ctx, space)? {
        args["space"] = s["key"].clone();
    }
    let back = ctx.api.tool("delete_topic", &args)?;
    let st = ctx.style;
    ctx.out.show(&back, || {
        let name = st.bold(back["name"].as_str().unwrap_or_default());
        format!("Restored topic {name}")
    });
    Ok(())
}

fn close(ctx: &Ctx, topic: &str, space: Option<&str>, close: bool) -> Done {
    let space = resolve::space(ctx, space)?;
    let topics = resolve::topics(ctx, space.as_ref().and_then(|s| s["id"].as_str()))?;
    let found = resolve::pick_topic(&topics, topic)?;
    let id = found["id"].as_str().unwrap_or_default();
    let updated = ctx.api.patch(
        &format!("/api/projects/{}", enc(id)),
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

fn show(ctx: &Ctx, topic: &str, space: Option<&str>) -> Done {
    let space = resolve::space(ctx, space)?;
    let topics = resolve::topics(ctx, space.as_ref().and_then(|s| s["id"].as_str()))?;
    let found = resolve::pick_topic(&topics, topic)?;
    let id = found["id"].as_str().unwrap_or_default();
    let mut p = ctx.api.get(&format!("/api/projects/{}", enc(id)))?;
    let notes = crate::notes::notes_of(ctx, "project", id)?;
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
    space: Option<&str>,
    status: Option<&str>,
    description: Option<String>,
    area: &[String],
    color: Option<&str>,
) -> Done {
    let name = name.trim();
    if name.is_empty() {
        return Err("the topic needs a name".into());
    }
    let space = resolve::need_space(ctx, space)?;
    let space_id = space["id"].as_str().unwrap_or_default();
    let existing = resolve::topics(ctx, Some(space_id))?;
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
        "space_id": space_id,
        "name": name,
        "status": status.map(topic_status).transpose()?.unwrap_or("active"),
        "position": order::after(last).unwrap_or_default(),
        "areas": crate::areas::ids(ctx, area)?,
    });
    if let Some(d) = description {
        body["description"] = json!(d);
    }
    if let Some(c) = color {
        body["color"] = json!(hue(c));
    }
    let made = ctx.api.post("/api/projects", &body)?;
    let st = ctx.style;
    let key = space["key"].as_str().unwrap_or_default();
    ctx.out
        .show(&made, || format!("Added topic {} in {key}", st.bold(name)));
    Ok(())
}

fn edit(ctx: &Ctx, a: EditArgs) -> Done {
    let space = resolve::space(ctx, a.space.as_deref())?;
    let topics = resolve::topics(ctx, space.as_ref().and_then(|s| s["id"].as_str()))?;
    let found = resolve::pick_topic(&topics, &a.topic)?;
    let mut body = Map::new();
    if let Some(n) = a.name {
        if n.trim().is_empty() {
            return Err("the name can't be empty".into());
        }
        body.insert("name".into(), json!(n.trim()));
    }
    if let Some(s) = &a.status {
        body.insert("status".into(), json!(topic_status(s)?));
    }
    if let Some(d) = a.description {
        body.insert("description".into(), json!(d));
    }
    if let Some(c) = &a.color {
        body.insert("color".into(), json!(hue(c)));
    }
    if let Some(list) = a.areas.apply(ctx, found)? {
        body.insert("areas".into(), list);
    }
    let beside = match (&a.before, &a.after) {
        (Some(t), _) => Some(("before", t)),
        (_, Some(t)) => Some(("after", t)),
        _ => None,
    };
    let place = match beside {
        Some((way, t)) => {
            let other = resolve::pick_topic(&topics, t)?;
            Some(json!({ "topic": found["id"], way: other["id"] }))
        }
        None => None,
    };
    if body.is_empty() && place.is_none() {
        return Err(
            "nothing to change; pass --name, --status, --color, --before, --after, -d, -a, --add-area or --remove-area".into(),
        );
    }
    let id = found["id"].as_str().unwrap_or_default();
    let path = format!("/api/projects/{}", enc(id));
    if let Some(args) = &place {
        ctx.api.tool("update_topic", args)?;
    }
    let updated = if body.is_empty() {
        ctx.api.get(&path)?
    } else {
        ctx.api.patch(&path, &Value::Object(body))?
    };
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
