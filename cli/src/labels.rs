//! `slate labels` and `slate label add`.

use clap::{Args, Subcommand};
use serde_json::json;

use crate::Ctx;
use crate::out::{Done, Fail, table};
use crate::quickadd;
use crate::resolve;

#[derive(Debug, Args)]
pub struct ListArgs {
    /// Space key or name, or `all`. Default: the one from `slate use`, else all.
    #[arg(short, long)]
    space: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Make a label.
    Add {
        /// Its name.
        name: String,
        /// Space key or name. Default: the one from `slate use`.
        #[arg(short, long, conflicts_with = "shared")]
        space: Option<String>,
        /// Make it usable in every space.
        #[arg(long)]
        shared: bool,
        /// A #rrggbb colour. Default: picked from the name, as the web app does.
        #[arg(long)]
        color: Option<String>,
    },
}

pub fn list(ctx: &Ctx, a: ListArgs) -> Done {
    let space = resolve::space(ctx, a.space.as_deref())?;
    let labels = resolve::labels(ctx, space.as_ref().and_then(|s| s["id"].as_str()))?;
    let spaces = resolve::spaces(ctx)?;
    let st = ctx.style;
    ctx.out.show(&json!({ "labels": labels }), || {
        if labels.is_empty() {
            return "No labels.".into();
        }
        let rows: Vec<Vec<String>> = labels
            .iter()
            .map(|l| {
                let color = l["color"].as_str().unwrap_or_default();
                let key = match l["space_id"].as_str() {
                    None => "shared",
                    Some(id) => spaces
                        .iter()
                        .find(|s| s["id"].as_str() == Some(id))
                        .and_then(|s| s["key"].as_str())
                        .unwrap_or(""),
                };
                vec![
                    format!(
                        "{} {}",
                        st.rgb(color, "●"),
                        l["name"].as_str().unwrap_or_default()
                    ),
                    st.dim(key),
                ]
            })
            .collect();
        table(&rows)
    });
    Ok(())
}

pub fn run(ctx: &Ctx, cmd: Command) -> Done {
    let Command::Add {
        name,
        space,
        shared,
        color,
    } = cmd;
    let name = name.trim().trim_start_matches('#').trim();
    if name.is_empty() {
        return Err("the label needs a name".into());
    }
    let space = if shared {
        None
    } else {
        Some(resolve::need_space(ctx, space.as_deref())?)
    };
    let space_id = space.as_ref().and_then(|s| s["id"].as_str());
    let existing = resolve::labels(ctx, space_id)?;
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
    let made = ctx.api.post(
        "/api/labels",
        &json!({"space_id": space_id, "name": name, "color": color}),
    )?;
    let st = ctx.style;
    let place = space
        .as_ref()
        .and_then(|s| s["key"].as_str())
        .unwrap_or("every space")
        .to_owned();
    ctx.out.show(&made, || {
        format!("Added label {} {name} in {place}", st.rgb(&color, "●"))
    });
    Ok(())
}
