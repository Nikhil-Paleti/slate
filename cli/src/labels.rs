//! `slate labels` and `slate label add|rename|rm|restore`.

use clap::Subcommand;
use serde_json::json;

use crate::Ctx;
use crate::out::{Done, Fail};
use crate::quickadd;
use crate::resolve;

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Make a label.
    Add {
        /// Its name.
        name: String,
        /// Labels are all shared now, so this changes nothing.
        #[arg(long, hide = true)]
        shared: bool,
        /// A #rrggbb colour. Default: picked from the name, as the web app does.
        #[arg(long)]
        color: Option<String>,
    },
    /// Give a label another name, on every task that has it.
    Rename {
        /// Its name now.
        label: String,
        /// The name it gets.
        name: String,
    },
    /// Delete a label. Its tasks stay, and restore puts it back on them.
    #[command(visible_alias = "delete")]
    Rm {
        /// Its name.
        label: String,
    },
    /// Bring a deleted label back, on the tasks that had it.
    Restore {
        /// Its whole name.
        label: String,
    },
}

pub fn list(ctx: &Ctx) -> Done {
    let labels = resolve::labels(ctx)?;
    let st = ctx.style;
    ctx.out.show(&json!({ "labels": labels }), || {
        if labels.is_empty() {
            return "No labels.".into();
        }
        labels
            .iter()
            .map(|l| {
                format!(
                    "{} {}",
                    st.rgb(l["color"].as_str().unwrap_or_default(), "●"),
                    l["name"].as_str().unwrap_or_default()
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    });
    Ok(())
}

pub fn run(ctx: &Ctx, cmd: Command) -> Done {
    match cmd {
        Command::Add { name, color, .. } => add(ctx, &name, color),
        Command::Rename { label, name } => rename(ctx, &label, &name),
        Command::Rm { label } => rm(ctx, &label),
        Command::Restore { label } => restore(ctx, &label),
    }
}

/// A name as typed, less the # it may have.
fn bare(name: &str) -> &str {
    name.trim().trim_start_matches('#').trim()
}

/// The id of the label with this name.
fn find(ctx: &Ctx, label: &str) -> Result<String, Fail> {
    resolve::label_ids(&resolve::labels(ctx)?, label)
        .into_iter()
        .next()
        .ok_or_else(|| Fail::new(format!("no label {label:?}")))
}

/// `slate label rename`.
fn rename(ctx: &Ctx, label: &str, name: &str) -> Done {
    let args = json!({ "label": find(ctx, label)?, "name": bare(name) });
    let out = ctx.api.tool("update_label", &args)?;
    ctx.out.show(&out, || {
        format!("Renamed label {} to {}", bare(label), bare(name))
    });
    Ok(())
}

/// `slate label rm`.
fn rm(ctx: &Ctx, label: &str) -> Done {
    let out = ctx
        .api
        .tool("delete_label", &json!({ "label": find(ctx, label)? }))?;
    ctx.out.show(&out, || {
        let name = out["deleted"].as_str().unwrap_or_default();
        format!("Deleted label {name}. slate label restore {name:?} brings it back.")
    });
    Ok(())
}

/// `slate label restore`.
fn restore(ctx: &Ctx, label: &str) -> Done {
    let args = json!({ "label": bare(label), "restore": true });
    let back = ctx.api.tool("delete_label", &args)?;
    let st = ctx.style;
    ctx.out.show(&back, || {
        let name = st.bold(back["name"].as_str().unwrap_or_default());
        format!("Restored label {name}")
    });
    Ok(())
}

/// `slate label add`.
fn add(ctx: &Ctx, name: &str, color: Option<String>) -> Done {
    let name = bare(name);
    if name.is_empty() {
        return Err("the label needs a name".into());
    }
    let existing = resolve::labels(ctx)?;
    if !resolve::label_ids(&existing, name).is_empty() {
        return Err(Fail::new(format!("there's already a label {name:?}")));
    }
    let color = match color {
        Some(c) => {
            let c = if c.starts_with('#') {
                c
            } else {
                format!("#{c}")
            };
            if c.len() != 7 || !c[1..].chars().all(|ch| ch.is_ascii_hexdigit()) {
                return Err(Fail::new(format!("{c:?} isn't a #rrggbb colour")));
            }
            c.to_ascii_lowercase()
        }
        None => quickadd::label_color(name).to_owned(),
    };
    let made = ctx
        .api
        .post("/api/v2/labels", &json!({"name": name, "color": color}))?;
    let st = ctx.style;
    ctx.out.show(&made, || {
        format!("Added label {} {name}", st.rgb(&color, "●"))
    });
    Ok(())
}
