//! `slate interests` and `slate interest add|show|start|park|archive|edit|week`.
//!
//! An interest is something he keeps coming back to (RL, pickleball). Any
//! number can be active; new ones start as someday.

use clap::{Args, Subcommand};
use serde_json::{Map, Value, json};

use crate::out::{Done, Fail, Style, table};
use crate::resolve::{enc, squash};
use crate::time::length;
use crate::{Ctx, order};

#[derive(Debug, Args)]
pub struct ListArgs {
    /// Include archived interests.
    #[arg(short, long)]
    all: bool,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Add an interest. It starts as someday unless --active.
    Add {
        /// Its name.
        name: String,
        /// One line on why it matters to you.
        #[arg(short, long)]
        why: Option<String>,
        /// Make it active now.
        #[arg(long)]
        active: bool,
    },
    /// Show one interest: why, spaces, next step, tasks and time.
    Show {
        /// Its name, or the start of it.
        interest: String,
    },
    /// Make an interest active.
    Start {
        /// Its name, or the start of it.
        interest: String,
    },
    /// Park an interest for someday.
    Park {
        /// Its name, or the start of it.
        interest: String,
    },
    /// Archive an interest you're done with.
    Archive {
        /// Its name, or the start of it.
        interest: String,
    },
    /// Rename an interest or change why it matters.
    Edit {
        /// Its name, or the start of it.
        interest: String,
        /// New name.
        #[arg(long)]
        name: Option<String>,
        /// One line on why it matters to you.
        #[arg(short, long)]
        why: Option<String>,
    },
    /// Time a week for an interest in a space: slate interest budget rl WRK 4h
    Budget {
        /// Its name, or the start of it.
        interest: String,
        /// The space, like WRK or Personal.
        space: String,
        /// 4h, 90m, or none to take the space off.
        length: String,
    },
    /// Time on each interest over the last seven days.
    Week,
}

pub fn all(ctx: &Ctx) -> Result<Vec<Value>, Fail> {
    let found = ctx.api.get("/api/interests")?;
    Ok(found["interests"].as_array().cloned().unwrap_or_default())
}

/// Picks an interest by its whole name without spaces, else the start of
/// one, as projects are picked.
pub fn pick<'a>(interests: &'a [Value], name: &str) -> Result<&'a Value, Fail> {
    let want = squash(name);
    let named = |i: &&Value| i["name"].as_str().map(squash).unwrap_or_default();
    let exact: Vec<&Value> = interests.iter().filter(|i| named(i) == want).collect();
    let found: Vec<&Value> = if exact.is_empty() && !want.is_empty() {
        interests
            .iter()
            .filter(|i| named(i).starts_with(&want))
            .collect()
    } else {
        exact
    };
    match found.as_slice() {
        [one] => Ok(one),
        [] => Err(Fail::new(format!("no interest {name:?}"))),
        many => Err(Fail::new(format!(
            "{name:?} could be {}; say more",
            many.iter()
                .filter_map(|i| i["name"].as_str())
                .collect::<Vec<_>>()
                .join(" or ")
        ))),
    }
}

/// The `interest_id` for an `--interest` flag: an interest's id, or null
/// for none, clear, no or -.
pub fn flag(ctx: &Ctx, name: &str) -> Result<Value, Fail> {
    if matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "none" | "clear" | "no" | "-"
    ) {
        return Ok(Value::Null);
    }
    let interests = all(ctx)?;
    Ok(pick(&interests, name)?["id"].clone())
}

fn state_cell(st: Style, s: &str) -> String {
    match s {
        "active" => st.blue(s),
        "someday" => st.yellow(s),
        _ => st.dim(s),
    }
}

fn spaces_cell(i: &Value) -> String {
    i["spaces"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join(" ")
}

fn next_cell(i: &Value) -> Option<String> {
    let n = &i["next_task"];
    let title = n["title"].as_str()?;
    Some(match n["identifier"].as_str() {
        Some(id) => format!("{id} {title}"),
        None => title.to_owned(),
    })
}

pub fn list(ctx: &Ctx, a: ListArgs) -> Done {
    let mut interests = all(ctx)?;
    if !a.all {
        interests.retain(|i| i["state"] != "archived");
    }
    let st = ctx.style;
    let found = json!({ "interests": interests });
    ctx.out.show(&found, || {
        if interests.is_empty() {
            return "No interests. Add one: slate interest add 'Rust'".into();
        }
        let rows: Vec<Vec<String>> = interests
            .iter()
            .map(|i| {
                let week = i["time"]["week_ms"].as_i64().unwrap_or(0);
                vec![
                    st.bold(i["name"].as_str().unwrap_or_default()),
                    state_cell(st, i["state"].as_str().unwrap_or_default()),
                    st.dim(&spaces_cell(i)),
                    if week > 0 {
                        length(week)
                    } else {
                        st.dim("–")
                    },
                    next_cell(i).unwrap_or_else(|| st.dim("no next step")),
                ]
            })
            .collect();
        table(&rows)
    });
    Ok(())
}

pub fn run(ctx: &Ctx, cmd: Command) -> Done {
    match cmd {
        Command::Add { name, why, active } => add(ctx, &name, why, active),
        Command::Show { interest } => show(ctx, &interest),
        Command::Start { interest } => set_state(ctx, &interest, "active"),
        Command::Park { interest } => set_state(ctx, &interest, "someday"),
        Command::Archive { interest } => set_state(ctx, &interest, "archived"),
        Command::Edit {
            interest,
            name,
            why,
        } => edit(ctx, &interest, name, why),
        Command::Budget {
            interest,
            space,
            length,
        } => budget(ctx, &interest, &space, &length),
        Command::Week => week(ctx),
    }
}

fn budget(ctx: &Ctx, interest: &str, space: &str, length: &str) -> Done {
    let minutes = crate::estimate::length(length)?;
    let spaces = crate::resolve::spaces(ctx)?;
    let space = crate::resolve::pick_space(&spaces, space)?;
    let space_id = space["id"].as_str().unwrap_or_default().to_owned();
    let interests = all(ctx)?;
    let found = pick(&interests, interest)?;
    let mut by_space = found["budget"].as_object().cloned().unwrap_or_default();
    match minutes {
        Value::Null => by_space.remove(&space_id),
        m => by_space.insert(space_id, m),
    };
    let mut body = Map::new();
    body.insert("budget".into(), Value::Object(by_space));
    let name = found["name"].as_str().unwrap_or_default().to_owned();
    let updated = patch(ctx, &name, body)?;
    let st = ctx.style;
    ctx.out.show(&updated, || {
        let parts: Vec<String> = updated["budget_by_key"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(k, m)| Some(format!("{} {k}", crate::estimate::show(m.as_i64()?))))
            .collect();
        let name = st.bold(updated["name"].as_str().unwrap_or_default());
        if parts.is_empty() {
            format!("{name} has no time budget now")
        } else {
            format!("{name}: {} a week", parts.join(", "))
        }
    });
    Ok(())
}

fn add(ctx: &Ctx, name: &str, why: Option<String>, active: bool) -> Done {
    let name = name.trim();
    if name.is_empty() {
        return Err("the interest needs a name".into());
    }
    let existing = all(ctx)?;
    if existing.iter().any(|i| {
        i["name"]
            .as_str()
            .is_some_and(|n| n.eq_ignore_ascii_case(name))
    }) {
        return Err(Fail::new(format!("there's already an interest {name:?}")));
    }
    let last = existing
        .iter()
        .filter_map(|i| i["position"].as_str())
        .max()
        .unwrap_or("");
    let mut body = json!({
        "name": name,
        "state": if active { "active" } else { "someday" },
        "position": order::after(last).unwrap_or_default(),
    });
    if let Some(w) = why {
        body["why"] = json!(w.trim());
    }
    let made = ctx.api.post("/api/interests", &body)?;
    let st = ctx.style;
    ctx.out.show(&made, || {
        format!(
            "Added {}  {}",
            st.bold(name),
            state_cell(st, made["state"].as_str().unwrap_or_default())
        )
    });
    Ok(())
}

fn patch(ctx: &Ctx, interest: &str, body: Map<String, Value>) -> Result<Value, Fail> {
    let interests = all(ctx)?;
    let found = pick(&interests, interest)?;
    let id = found["id"].as_str().unwrap_or_default();
    Ok(ctx
        .api
        .patch(&format!("/api/interests/{}", enc(id)), &Value::Object(body))?)
}

fn set_state(ctx: &Ctx, interest: &str, state: &str) -> Done {
    let mut body = Map::new();
    body.insert("state".into(), json!(state));
    let updated = patch(ctx, interest, body)?;
    let st = ctx.style;
    ctx.out.show(&updated, || {
        format!(
            "{}  {}",
            st.bold(updated["name"].as_str().unwrap_or_default()),
            state_cell(st, updated["state"].as_str().unwrap_or_default())
        )
    });
    Ok(())
}

fn edit(ctx: &Ctx, interest: &str, name: Option<String>, why: Option<String>) -> Done {
    let mut body = Map::new();
    if let Some(n) = name {
        if n.trim().is_empty() {
            return Err("the name can't be empty".into());
        }
        body.insert("name".into(), json!(n.trim()));
    }
    if let Some(w) = why {
        body.insert("why".into(), json!(w.trim()));
    }
    if body.is_empty() {
        return Err("nothing to change; pass --name or --why".into());
    }
    let updated = patch(ctx, interest, body)?;
    let st = ctx.style;
    ctx.out.show(&updated, || {
        format!(
            "Updated {}",
            st.bold(updated["name"].as_str().unwrap_or_default())
        )
    });
    Ok(())
}

fn show(ctx: &Ctx, interest: &str) -> Done {
    let interests = all(ctx)?;
    let mut i = pick(&interests, interest)?.clone();
    let id = i["id"].as_str().unwrap_or_default().to_owned();
    i["note_list"] = ctx.api.get(&format!("/api/interests/{}", enc(&id)))?["note_list"].take();
    let i = &i;
    let st = ctx.style;
    ctx.out.show(i, || {
        let mut lines = vec![format!(
            "{}  {}  {}",
            st.bold(i["name"].as_str().unwrap_or_default()),
            state_cell(st, i["state"].as_str().unwrap_or_default()),
            st.dim(&spaces_cell(i))
        )];
        if let Some(why) = i["why"].as_str().filter(|w| !w.is_empty()) {
            lines.push(why.to_owned());
        }
        if let Some(text) = i["notes"].as_str().map(str::trim).filter(|t| !t.is_empty()) {
            lines.push(String::new());
            lines.push(text.to_owned());
        }
        lines.push(String::new());
        let c = &i["counts"];
        let mut rows = vec![
            vec![
                st.dim("Next"),
                next_cell(i).unwrap_or_else(|| st.dim("no open task")),
            ],
            vec![
                st.dim("Tasks"),
                format!(
                    "{} open, {} done",
                    c["open_tasks"].as_i64().unwrap_or(0),
                    c["done_tasks"].as_i64().unwrap_or(0)
                ),
            ],
        ];
        for (label, key) in [("Projects", "projects"), ("Habits", "habits")] {
            let n = c[key].as_i64().unwrap_or(0);
            if n > 0 {
                rows.push(vec![st.dim(label), n.to_string()]);
            }
        }
        rows.push(vec![
            st.dim("Time"),
            format!(
                "{} this week, {} in all",
                length(i["time"]["week_ms"].as_i64().unwrap_or(0)),
                length(i["time"]["total_ms"].as_i64().unwrap_or(0))
            ),
        ]);
        lines.push(table(&rows).trim_end().to_owned());
        let notes = i["note_list"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        if !notes.is_empty() {
            lines.push(String::new());
            lines.push(crate::notes::text(st, notes));
        }
        lines.join("\n") + "\n"
    });
    Ok(())
}

/// Time on each active or someday interest with any this week, most first.
fn week(ctx: &Ctx) -> Done {
    let mut interests = all(ctx)?;
    interests.retain(|i| i["state"] != "archived");
    let ms = |i: &Value| i["time"]["week_ms"].as_i64().unwrap_or(0);
    interests.sort_by_key(|i| std::cmp::Reverse(ms(i)));
    let total: i64 = interests.iter().map(ms).sum();
    let most = interests.first().map(ms).unwrap_or(0).max(1);
    let st = ctx.style;
    let found = json!({ "interests": interests, "total_ms": total });
    ctx.out.show(&found, || {
        if total == 0 {
            return "No time on interests in the last seven days.".into();
        }
        let mut rows: Vec<Vec<String>> = interests
            .iter()
            .filter(|i| ms(i) > 0)
            .map(|i| {
                let width = ((ms(i) * 20 + most - 1) / most) as usize;
                vec![
                    st.bold(i["name"].as_str().unwrap_or_default()),
                    length(ms(i)),
                    st.blue(&"█".repeat(width)),
                ]
            })
            .collect();
        rows.push(vec![st.dim("Total"), length(total), String::new()]);
        table(&rows)
    });
    Ok(())
}
