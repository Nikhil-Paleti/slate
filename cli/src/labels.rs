//! `slate labels` and `slate label add`.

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
    let Command::Add { name, color, .. } = cmd;
    let name = name.trim().trim_start_matches('#').trim();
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
