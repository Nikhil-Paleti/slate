//! `slate context` and `slate apply`: the agent tools get_context and batch,
//! from the terminal. Agents that run commands can take a whole picture, or
//! make many changes, in one call.

use std::io::Read;

use clap::Args;
use serde_json::{Value, json};

use crate::Ctx;
use crate::out::{Done, Fail};

/// `slate context`.
pub fn context(ctx: &Ctx) -> Done {
    let out = ctx.api.get("/api/context")?;
    let st = ctx.style;
    ctx.out.show(&out, || {
        let mut lines = Vec::new();
        for s in out["spaces"].as_array().into_iter().flatten() {
            if !lines.is_empty() {
                lines.push(String::new());
            }
            lines.push(format!(
                "{} ({})  {} open",
                st.bold(s["name"].as_str().unwrap_or_default()),
                s["key"].as_str().unwrap_or_default(),
                s["open_tasks"].as_i64().unwrap_or_default()
            ));
            for t in s["timers"].as_array().into_iter().flatten() {
                lines.push(format!(
                    "  timer  {} {} ({} min)",
                    t["task"].as_str().unwrap_or_default(),
                    t["title"].as_str().unwrap_or_default(),
                    t["minutes"].as_i64().unwrap_or_default()
                ));
            }
            for t in s["in_progress"].as_array().into_iter().flatten() {
                lines.push(format!(
                    "  doing  {} {}",
                    t["id"].as_str().unwrap_or_default(),
                    t["title"].as_str().unwrap_or_default()
                ));
            }
            let habits: Vec<String> = s["habits"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|h| h["today"]["due"] == true || h["today"]["done"] == true)
                .map(|h| {
                    let mark = if h["today"]["done"] == true {
                        "✓"
                    } else {
                        "○"
                    };
                    format!("{mark} {}", h["name"].as_str().unwrap_or_default())
                })
                .collect();
            if !habits.is_empty() {
                lines.push(format!("  habits {}", habits.join(", ")));
            }
            let interests = names(&s["interests"]);
            if !interests.is_empty() {
                lines.push(format!("  into   {interests}"));
            }
            let projects: Vec<String> = s["projects"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|p| p["status"] != "done" && p["status"] != "canceled")
                .map(|p| {
                    format!(
                        "{} {}/{}",
                        p["name"].as_str().unwrap_or_default(),
                        p["done"].as_i64().unwrap_or_default(),
                        p["total"].as_i64().unwrap_or_default()
                    )
                })
                .collect();
            if !projects.is_empty() {
                lines.push(format!("  projects {}", projects.join(", ")));
            }
        }
        let loose = names(&out["shared"]["interests"]);
        if !loose.is_empty() {
            lines.push(String::new());
            lines.push(format!("Not in a space yet: {loose}"));
        }
        lines.join("\n")
    });
    Ok(())
}

fn names(list: &Value) -> String {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| i["name"].as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

#[derive(Args, Debug)]
pub struct ApplyArgs {
    /// A JSON file of steps, or - (or nothing) for stdin: [{"tool":
    /// "create_task", "args": {...}, "as": "t"}, ...] or {"steps": [...]}.
    file: Option<String>,
    /// Check every step and show the result, but save nothing.
    #[arg(long)]
    dry_run: bool,
    /// A retry key: running the same steps with the same key again does
    /// nothing twice.
    #[arg(long)]
    key: Option<String>,
}

/// `slate apply`.
pub fn apply(ctx: &Ctx, args: ApplyArgs) -> Done {
    let text = match args.file.as_deref() {
        None | Some("-") => {
            let mut s = String::new();
            std::io::stdin()
                .read_to_string(&mut s)
                .map_err(|e| Fail::new(format!("can't read stdin: {e}")))?;
            s
        }
        Some(path) => std::fs::read_to_string(path)
            .map_err(|e| Fail::new(format!("can't read {path}: {e}")))?,
    };
    let given: Value = serde_json::from_str(&text)
        .map_err(|e| Fail::new(format!("the steps aren't JSON: {e}")))?;
    let mut body = match given {
        Value::Array(steps) => json!({ "steps": steps }),
        Value::Object(_) => given,
        _ => return Err(Fail::new("give a list of steps, or {\"steps\": [...]}")),
    };
    if args.dry_run {
        body["dry_run"] = json!(true);
    }
    if let Some(k) = args.key {
        body["key"] = json!(k);
    }
    let out = ctx.api.post("/api/batch", &body)?;
    let st = ctx.style;
    ctx.out.show(&out, || {
        if out["already_done"] == true {
            return "Already ran with this key, so nothing was done again.".into();
        }
        let mut lines: Vec<String> = out["steps"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|s| {
                let item = &s["item"];
                let what = item["id"]
                    .as_str()
                    .filter(|id| id.contains('-') && item["title"].is_string())
                    .map(|id| format!("{id} {}", item["title"].as_str().unwrap_or_default()))
                    .or_else(|| item["name"].as_str().map(str::to_owned))
                    .or_else(|| item["habit"]["name"].as_str().map(str::to_owned))
                    .unwrap_or_default();
                format!(
                    "{:>2}. {}  {what}",
                    s["step"].as_i64().unwrap_or_default(),
                    st.dim(s["tool"].as_str().unwrap_or_default())
                )
            })
            .collect();
        if out["dry_run"] == true {
            lines.push("Dry run: nothing was saved.".into());
        }
        lines.join("\n")
    });
    Ok(())
}
