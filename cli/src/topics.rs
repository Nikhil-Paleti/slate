//! `slate topics` and `slate topic add|edit|show`.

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
    /// Space key or name, or `all`. Default: the one from `slate use`, else all.
    #[arg(short, long)]
    space: Option<String>,

    /// Include done and canceled topics.
    #[arg(short, long)]
    all: bool,

    /// Only archived topics (archived themselves or with their areas).
    #[arg(long, conflicts_with = "with_archived")]
    archived: bool,

    /// Archived topics too.
    #[arg(long)]
    with_archived: bool,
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
    },
    /// Change a topic.
    Edit {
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
        #[command(flatten)]
        areas: crate::areas::Change,
    },
    /// Archive a topic: it and everything in it leave lists, but stay
    /// editable and searchable.
    Archive {
        /// Its name, or the start of it.
        topic: String,
        /// Look in this space only.
        #[arg(short, long)]
        space: Option<String>,
    },
    /// Bring an archived topic back, with what it took along.
    Unarchive {
        /// Its name, or the start of it.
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

pub fn list(ctx: &Ctx, a: ListArgs) -> Done {
    let space = resolve::space(ctx, a.space.as_deref())?;
    let space_id = space.as_ref().and_then(|s| s["id"].as_str());
    let mut topics = resolve::topics(ctx, space_id)?;
    let archived = |p: &Value| p["archived"].as_bool() == Some(true);
    if a.archived {
        topics.retain(archived);
    } else if !a.with_archived {
        topics.retain(|p| !archived(p));
    }
    if !a.all && !a.archived {
        topics.retain(|p| !matches!(p["status"].as_str(), Some("done" | "canceled")));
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
                row.push(status_cell(st, p["status"].as_str().unwrap_or_default()));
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
        } => add(
            ctx,
            &name,
            space.as_deref(),
            status.as_deref(),
            description,
            &area,
        ),
        Command::Edit {
            topic,
            space,
            name,
            status,
            description,
            areas,
        } => edit(
            ctx,
            &topic,
            space.as_deref(),
            name,
            status.as_deref(),
            description,
            &areas,
        ),
        Command::Show { topic, space } => show(ctx, &topic, space.as_deref()),
        Command::Archive { topic, space } => archive(ctx, &topic, space.as_deref(), true),
        Command::Unarchive { topic, space } => archive(ctx, &topic, space.as_deref(), false),
    }
}

fn archive(ctx: &Ctx, topic: &str, space: Option<&str>, archive: bool) -> Done {
    let space = resolve::space(ctx, space)?;
    let topics = resolve::topics(ctx, space.as_ref().and_then(|s| s["id"].as_str()))?;
    let found = resolve::pick_topic(&topics, topic)?;
    let at = if archive {
        json!(crate::edit::now_ms())
    } else {
        Value::Null
    };
    let id = found["id"].as_str().unwrap_or_default();
    let updated = ctx.api.patch(
        &format!("/api/projects/{}", enc(id)),
        &json!({ "archived_at": at }),
    )?;
    let st = ctx.style;
    ctx.out.show(&updated, || {
        let name = st.bold(updated["name"].as_str().unwrap_or_default());
        if archive {
            format!("Archived topic {name} and what's in it")
        } else if updated["archived"].as_bool() == Some(true) {
            format!("Unarchived topic {name}; its areas are still archived")
        } else {
            format!("Brought back topic {name}")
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
    let made = ctx.api.post("/api/projects", &body)?;
    let st = ctx.style;
    let key = space["key"].as_str().unwrap_or_default();
    ctx.out
        .show(&made, || format!("Added topic {} in {key}", st.bold(name)));
    Ok(())
}

fn edit(
    ctx: &Ctx,
    topic: &str,
    space: Option<&str>,
    name: Option<String>,
    status: Option<&str>,
    description: Option<String>,
    areas: &crate::areas::Change,
) -> Done {
    let space = resolve::space(ctx, space)?;
    let topics = resolve::topics(ctx, space.as_ref().and_then(|s| s["id"].as_str()))?;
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
    if let Some(list) = areas.apply(ctx, found)? {
        body.insert("areas".into(), list);
    }
    if body.is_empty() {
        return Err(
            "nothing to change; pass --name, --status, -d, -a, --add-area or --remove-area".into(),
        );
    }
    let id = found["id"].as_str().unwrap_or_default();
    let updated = ctx
        .api
        .patch(&format!("/api/projects/{}", enc(id)), &Value::Object(body))?;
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
