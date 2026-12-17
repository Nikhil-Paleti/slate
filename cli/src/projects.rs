//! `slate projects` and `slate project add|edit|show`.

use clap::{Args, Subcommand};
use serde_json::{Map, Value, json};

use crate::out::{Done, Fail, Style, table};
use crate::resolve::{self, enc};
use crate::{Ctx, order};

const STATUSES: &[&str] = &["planned", "active", "paused", "done", "canceled"];

fn project_status(word: &str) -> Result<&'static str, Fail> {
    let w = word.trim().to_ascii_lowercase();
    let w = match w.as_str() {
        "cancelled" => "canceled",
        "complete" | "completed" => "done",
        "on_hold" | "hold" => "paused",
        w => w,
    };
    STATUSES.iter().find(|s| **s == w).copied().ok_or_else(|| {
        Fail::new(format!(
            "unknown project status {word:?}; use {}",
            STATUSES.join(", ")
        ))
    })
}

#[derive(Debug, Args)]
pub struct ListArgs {
    /// Space key or name, or `all`. Default: the one from `slate use`, else all.
    #[arg(short, long)]
    space: Option<String>,

    /// Include done and canceled projects.
    #[arg(short, long)]
    all: bool,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Make a project.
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
        /// An interest it's for (see slate interests).
        #[arg(short, long)]
        interest: Option<String>,
    },
    /// Change a project.
    Edit {
        /// Its name, or the start of it.
        project: String,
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
        /// An interest it's for, or none.
        #[arg(short, long)]
        interest: Option<String>,
    },
    /// Show a project: status, progress, description and notes.
    Show {
        /// Its name, or the start of it.
        project: String,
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
    let mut projects = resolve::projects(ctx, space_id)?;
    if !a.all {
        projects.retain(|p| !matches!(p["status"].as_str(), Some("done" | "canceled")));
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
    let found = json!({ "projects": projects });
    ctx.out.show(&found, || {
        if projects.is_empty() {
            return "No projects.".into();
        }
        let rows: Vec<Vec<String>> = projects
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
            interest,
        } => add(
            ctx,
            &name,
            space.as_deref(),
            status.as_deref(),
            description,
            interest,
        ),
        Command::Edit {
            project,
            space,
            name,
            status,
            description,
            interest,
        } => edit(
            ctx,
            &project,
            space.as_deref(),
            name,
            status.as_deref(),
            description,
            interest,
        ),
        Command::Show { project, space } => show(ctx, &project, space.as_deref()),
    }
}

fn show(ctx: &Ctx, project: &str, space: Option<&str>) -> Done {
    let space = resolve::space(ctx, space)?;
    let projects = resolve::projects(ctx, space.as_ref().and_then(|s| s["id"].as_str()))?;
    let found = resolve::pick_project(&projects, project)?;
    let id = found["id"].as_str().unwrap_or_default();
    let p = ctx.api.get(&format!("/api/projects/{}", enc(id)))?;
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
        let notes = p["note_list"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        if !notes.is_empty() {
            out.push_str(&format!("\n\n{}", crate::notes::text(st, notes)));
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
    interest: Option<String>,
) -> Done {
    let name = name.trim();
    if name.is_empty() {
        return Err("the project needs a name".into());
    }
    let space = resolve::need_space(ctx, space)?;
    let space_id = space["id"].as_str().unwrap_or_default();
    let existing = resolve::projects(ctx, Some(space_id))?;
    if existing.iter().any(|p| {
        p["name"]
            .as_str()
            .is_some_and(|n| n.eq_ignore_ascii_case(name))
    }) {
        return Err(Fail::new(format!("there's already a project {name:?}")));
    }
    let last = existing
        .iter()
        .filter_map(|p| p["position"].as_str())
        .max()
        .unwrap_or("");
    let mut body = json!({
        "space_id": space_id,
        "name": name,
        "status": status.map(project_status).transpose()?.unwrap_or("active"),
        "position": order::after(last).unwrap_or_default(),
    });
    if let Some(d) = description {
        body["description"] = json!(d);
    }
    if let Some(i) = interest {
        body["interest_id"] = crate::interests::flag(ctx, &i)?;
    }
    let made = ctx.api.post("/api/projects", &body)?;
    let st = ctx.style;
    let key = space["key"].as_str().unwrap_or_default();
    ctx.out.show(&made, || {
        format!("Added project {} in {key}", st.bold(name))
    });
    Ok(())
}

fn edit(
    ctx: &Ctx,
    project: &str,
    space: Option<&str>,
    name: Option<String>,
    status: Option<&str>,
    description: Option<String>,
    interest: Option<String>,
) -> Done {
    let space = resolve::space(ctx, space)?;
    let projects = resolve::projects(ctx, space.as_ref().and_then(|s| s["id"].as_str()))?;
    let found = resolve::pick_project(&projects, project)?;
    let mut body = Map::new();
    if let Some(n) = name {
        if n.trim().is_empty() {
            return Err("the name can't be empty".into());
        }
        body.insert("name".into(), json!(n.trim()));
    }
    if let Some(s) = status {
        body.insert("status".into(), json!(project_status(s)?));
    }
    if let Some(d) = description {
        body.insert("description".into(), json!(d));
    }
    if let Some(i) = interest {
        body.insert("interest_id".into(), crate::interests::flag(ctx, &i)?);
    }
    if body.is_empty() {
        return Err("nothing to change; pass --name, --status, -d or -i".into());
    }
    let id = found["id"].as_str().unwrap_or_default();
    let updated = ctx
        .api
        .patch(&format!("/api/projects/{}", enc(id)), &Value::Object(body))?;
    let st = ctx.style;
    ctx.out.show(&updated, || {
        format!(
            "Updated project {}  {}",
            st.bold(updated["name"].as_str().unwrap_or_default()),
            status_cell(st, updated["status"].as_str().unwrap_or_default())
        )
    });
    Ok(())
}
