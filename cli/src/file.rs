//! `slate file add` and `slate file get`: the pictures descriptions show.
//! A text names one by its id, as `![Garden gate](slate-file:…)`.

use std::fs;
use std::path::{Path, PathBuf};

use clap::Subcommand;
use serde_json::json;

use crate::out::{Done, Fail};
use crate::resolve::enc;
use crate::{Ctx, tasks};

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Send a picture and print the Markdown that shows it:
    /// slate file add gate.png --to 7k3m
    Add {
        /// A PNG, JPEG, GIF, WebP or AVIF.
        path: PathBuf,
        /// Show it at the end of this task's or note's description.
        #[arg(long, value_name = "TASK")]
        to: Option<String>,
    },
    /// Save a picture: slate file get 0198c1f2 -o gate.png
    Get {
        /// Its id, as in slate-file:0198c1f2.
        id: String,
        /// Where to, or - for standard output. Default: its own name, here,
        /// if nothing has it yet.
        #[arg(short, long, value_name = "PATH")]
        output: Option<PathBuf>,
    },
}

pub fn run(ctx: &Ctx, c: Command) -> Done {
    match c {
        Command::Add { path, to } => add(ctx, &path, to.as_deref()),
        Command::Get { id, output } => get(ctx, &id, output),
    }
}

fn add(ctx: &Ctx, path: &Path, to: Option<&str>) -> Done {
    // Found first: a picture sent for a task that isn't there helps nobody.
    let task = to.map(|key| tasks::get(ctx, key)).transpose()?;
    let shown = path.display();
    let file = fs::File::open(path).map_err(|e| format!("can't read {shown}: {e}"))?;
    if file.metadata().is_ok_and(|m| m.is_dir()) {
        return Err(Fail::new(format!("{shown} is a folder")));
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let mut sent = ctx
        .api
        .send_file(&format!("/api/v2/files?name={}", enc(&name)), file)?;
    let markdown = sent["markdown"].as_str().unwrap_or_default().to_owned();
    if let Some(task) = &task {
        let was = task["description"].as_str().unwrap_or_default().trim_end();
        let gap = if was.is_empty() { "" } else { "\n\n" };
        let id = task["short_id"].as_str().unwrap_or_default();
        ctx.api.patch(
            &format!("/api/v2/tasks/{}", enc(id)),
            &json!({ "description": format!("{was}{gap}{markdown}") }),
        )?;
        sent["task"] = json!(id);
    }
    ctx.out.show(&sent, || match sent["task"].as_str() {
        Some(id) => format!("{markdown}\nAdded to {id}"),
        None => markdown.clone(),
    });
    Ok(())
}

/// The last part of a name someone gave a file, so it can't lead elsewhere.
fn own_name(name: &str) -> Option<&str> {
    name.rsplit(['/', '\\'])
        .next()
        .map(str::trim)
        .filter(|n| !n.is_empty() && !n.starts_with('.') && !n.contains(':'))
}

fn get(ctx: &Ctx, id: &str, output: Option<PathBuf>) -> Done {
    let id = id.trim().trim_start_matches("slate-file:");
    let path = format!("/api/v2/files/{}", enc(id));
    let mut file = ctx.api.get(&path)?;
    let content = format!("{path}/content");
    if output.as_deref() == Some(Path::new("-")) {
        ctx.api.save_file(&content, &mut std::io::stdout().lock())?;
        return Ok(());
    }
    let to = match output {
        Some(p) => p,
        None => {
            let name = own_name(file["name"].as_str().unwrap_or_default()).unwrap_or(id);
            let p = PathBuf::from(name);
            if p.exists() {
                return Err(Fail::new(format!(
                    "{name} is here already; say where to with -o"
                )));
            }
            p
        }
    };
    let shown = to.display().to_string();
    let failed = |e: std::io::Error| Fail::new(format!("can't write {shown}: {e}"));
    // Whole or not at all: under another name until it's all there.
    let mut part = to.clone().into_os_string();
    part.push(".part");
    let part = PathBuf::from(part);
    let mut out = fs::File::create(&part).map_err(failed)?;
    let saved = ctx
        .api
        .save_file(&content, &mut out)
        .map_err(Fail::from)
        .and_then(|()| fs::rename(&part, &to).map_err(failed));
    if saved.is_err() {
        let _ = fs::remove_file(&part);
    }
    saved?;
    file["path"] = json!(shown);
    ctx.out.show(&file, || format!("Saved {shown}"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::own_name;

    #[test]
    fn a_name_stays_in_this_folder() {
        for (name, want) in [
            ("gate.png", Some("gate.png")),
            ("../../etc/gate.png", Some("gate.png")),
            ("C:\\x\\gate.png", Some("gate.png")),
            ("..", None),
            (".bashrc", None),
            ("C:gate.png", None),
            ("", None),
        ] {
            assert_eq!(own_name(name), want, "{name:?}");
        }
    }
}
