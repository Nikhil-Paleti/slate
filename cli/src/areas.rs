//! `slate areas` and `slate area add|show|start|park|close|edit|week`.
//!
//! An area is a part of life that keeps going (Home, Rust). Any
//! number can be active; new ones start as someday.

use clap::{Args, Subcommand};
use serde_json::{Map, Value, json};

use crate::out::{Done, Fail, Style, table};
use crate::resolve::{enc, squash};
use crate::time::length;
use crate::{Ctx, order};

#[derive(Debug, Args)]
pub struct ListArgs {
    /// Closed areas too.
    #[arg(short, long)]
    all: bool,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Add an area. It starts as someday unless --active.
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
    /// Show one area: why, spaces, next step, tasks and time.
    Show {
        /// Its name, or the start of it.
        area: String,
    },
    /// Make an area active, a closed one too.
    #[command(visible_alias = "reopen")]
    Start {
        /// Its name, or the start of it.
        area: String,
    },
    /// Park an area for someday.
    Park {
        /// Its name, or the start of it.
        area: String,
    },
    /// Close an area you're done with. What's also in another open area
    /// stays there.
    #[command(alias = "archive")]
    Close {
        /// Its name, or the start of it.
        area: String,
    },
    /// Rename an area or change why it matters.
    Edit {
        /// Its name, or the start of it.
        area: String,
        /// New name.
        #[arg(long)]
        name: Option<String>,
        /// One line on why it matters to you.
        #[arg(short, long)]
        why: Option<String>,
    },
    /// Time a week for an area in a space: slate area budget rl WRK 4h
    Budget {
        /// Its name, or the start of it.
        area: String,
        /// The space, like WRK or Personal.
        space: String,
        /// 4h, 90m, or none to take the space off.
        length: String,
    },
    /// Time on each area over the last seven days.
    Week,
}

pub fn all(ctx: &Ctx) -> Result<Vec<Value>, Fail> {
    let found = ctx.api.get("/api/interests")?;
    Ok(found["interests"].as_array().cloned().unwrap_or_default())
}

/// Picks an area by its whole name without spaces, else the start of
/// one, as topics are picked.
pub fn pick<'a>(areas: &'a [Value], name: &str) -> Result<&'a Value, Fail> {
    let want = squash(name);
    let named = |i: &&Value| i["name"].as_str().map(squash).unwrap_or_default();
    let exact: Vec<&Value> = areas.iter().filter(|i| named(i) == want).collect();
    let found: Vec<&Value> = if exact.is_empty() && !want.is_empty() {
        areas
            .iter()
            .filter(|i| named(i).starts_with(&want))
            .collect()
    } else {
        exact
    };
    match found.as_slice() {
        [one] => Ok(one),
        [] => Err(Fail::new(format!("no area {name:?}"))),
        many => Err(Fail::new(format!(
            "{name:?} could be {}; say more",
            many.iter()
                .filter_map(|i| i["name"].as_str())
                .collect::<Vec<_>>()
                .join(" or ")
        ))),
    }
}

/// Which areas, for `edit`: the whole list, or changes to it.
#[derive(Debug, Args)]
pub struct Change {
    /// Put it in these areas instead; repeat for more, the main one first.
    #[arg(
        short = 'a',
        long = "area",
        value_name = "AREA",
        alias = "interest",
        short_alias = 'i'
    )]
    set: Vec<String>,

    /// Put it in one more area; repeat for more.
    #[arg(long, value_name = "AREA")]
    add_area: Vec<String>,

    /// Take it out of an area; repeat for more.
    #[arg(long, value_name = "AREA")]
    remove_area: Vec<String>,
}

impl Change {
    /// The new `areas` for `item`, or `None` when no flag was given.
    pub fn apply(&self, ctx: &Ctx, item: &Value) -> Result<Option<Value>, Fail> {
        if self.set.is_empty() && self.add_area.is_empty() && self.remove_area.is_empty() {
            return Ok(None);
        }
        let mut ids = if self.set.is_empty() {
            strings(&item["areas"])
        } else {
            ids(ctx, &self.set)?
        };
        for id in self::ids(ctx, &self.add_area)? {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        let gone = self::ids(ctx, &self.remove_area)?;
        ids.retain(|i| !gone.contains(i));
        Ok(Some(json!(ids)))
    }

    /// Says so on stderr when a removed area is still there: the topic of
    /// `saved` is in it.
    pub fn note_left(&self, ctx: &Ctx, saved: &Value) -> Result<(), Fail> {
        let left = strings(&saved["areas"]);
        for name in &self.remove_area {
            if left.contains(&ids(ctx, std::slice::from_ref(name))?.concat()) {
                eprintln!("Still in {name}: its topic is in that area");
            }
        }
        Ok(())
    }
}

fn strings(list: &Value) -> Vec<String> {
    serde_json::from_value(list.clone()).unwrap_or_default()
}

/// The area ids for some `--area` flags, in order, each once. One of them
/// can be none, clear, no or - for no area at all.
pub fn ids(ctx: &Ctx, names: &[String]) -> Result<Vec<String>, Fail> {
    let mut out: Vec<String> = Vec::new();
    if names.is_empty() {
        return Ok(out);
    }
    let areas = all(ctx)?;
    for name in names.iter().filter(|n| !is_none(n)) {
        let id = pick(&areas, name)?["id"].as_str().unwrap_or_default();
        if !out.iter().any(|o| o == id) {
            out.push(id.to_owned());
        }
    }
    Ok(out)
}

fn is_none(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "none" | "clear" | "no" | "-"
    )
}

/// The one area a habit's `--area` flag names: its id, or null for none,
/// clear, no or -.
pub fn flag(ctx: &Ctx, name: &str) -> Result<Value, Fail> {
    if is_none(name) {
        return Ok(Value::Null);
    }
    let areas = all(ctx)?;
    Ok(pick(&areas, name)?["id"].clone())
}

fn state_cell(st: Style, s: &str) -> String {
    match s {
        "active" => st.blue(s),
        "someday" => st.yellow(s),
        "archived" => st.dim("closed"),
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
    let mut areas = all(ctx)?;
    if !a.all {
        areas.retain(|i| i["state"] != "archived");
    }
    let st = ctx.style;
    let found = json!({ "interests": areas });
    ctx.out.show(&found, || {
        if areas.is_empty() {
            return "No areas. Add one: slate area add 'Rust'".into();
        }
        let rows: Vec<Vec<String>> = areas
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
        Command::Show { area } => show(ctx, &area),
        Command::Start { area } => set_state(ctx, &area, "active"),
        Command::Park { area } => set_state(ctx, &area, "someday"),
        Command::Close { area } => set_state(ctx, &area, "archived"),
        Command::Edit { area, name, why } => edit(ctx, &area, name, why),
        Command::Budget {
            area,
            space,
            length,
        } => budget(ctx, &area, &space, &length),
        Command::Week => week(ctx),
    }
}

fn budget(ctx: &Ctx, area: &str, space: &str, length: &str) -> Done {
    let minutes = crate::estimate::length(length)?;
    let spaces = crate::resolve::spaces(ctx)?;
    let space = crate::resolve::pick_space(&spaces, space)?;
    let key = space["key"].as_str().unwrap_or_default().to_owned();
    let areas = all(ctx)?;
    let found = pick(&areas, area)?;
    let id = found["id"].as_str().unwrap_or_default().to_owned();
    // set_budget changes this one space's share in a single write, so a
    // change made elsewhere to another space's share in the meantime stays.
    ctx.api.tool(
        "set_budget",
        &json!({"area": id, "per_week": {key: minutes}}),
    )?;
    let updated = ctx.api.get(&format!("/api/interests/{}", enc(&id)))?;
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
        return Err("the area needs a name".into());
    }
    let existing = all(ctx)?;
    if existing.iter().any(|i| {
        i["name"]
            .as_str()
            .is_some_and(|n| n.eq_ignore_ascii_case(name))
    }) {
        return Err(Fail::new(format!("there's already an area {name:?}")));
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

fn patch(ctx: &Ctx, area: &str, body: Map<String, Value>) -> Result<Value, Fail> {
    let areas = all(ctx)?;
    let found = pick(&areas, area)?;
    let id = found["id"].as_str().unwrap_or_default();
    Ok(ctx
        .api
        .patch(&format!("/api/interests/{}", enc(id)), &Value::Object(body))?)
}

fn set_state(ctx: &Ctx, area: &str, state: &str) -> Done {
    let mut body = Map::new();
    body.insert("state".into(), json!(state));
    let updated = patch(ctx, area, body)?;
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

fn edit(ctx: &Ctx, area: &str, name: Option<String>, why: Option<String>) -> Done {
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
    let updated = patch(ctx, area, body)?;
    let st = ctx.style;
    ctx.out.show(&updated, || {
        format!(
            "Updated {}",
            st.bold(updated["name"].as_str().unwrap_or_default())
        )
    });
    Ok(())
}

fn show(ctx: &Ctx, area: &str) -> Done {
    let areas = all(ctx)?;
    let mut i = pick(&areas, area)?.clone();
    let id = i["id"].as_str().unwrap_or_default().to_owned();
    i["note_list"] = json!(crate::notes::notes_of(ctx, "interest", &id)?);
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
        for (label, key) in [("Topics", "projects"), ("Habits", "habits")] {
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

/// Time on each active or someday area with any this week, most first.
fn week(ctx: &Ctx) -> Done {
    let mut areas = all(ctx)?;
    areas.retain(|i| i["state"] != "archived");
    let ms = |i: &Value| i["time"]["week_ms"].as_i64().unwrap_or(0);
    areas.sort_by_key(|i| std::cmp::Reverse(ms(i)));
    let total: i64 = areas.iter().map(ms).sum();
    let most = areas.first().map(ms).unwrap_or(0).max(1);
    let st = ctx.style;
    let found = json!({ "interests": areas, "total_ms": total });
    ctx.out.show(&found, || {
        if total == 0 {
            return "No time on areas in the last seven days.".into();
        }
        let mut rows: Vec<Vec<String>> = areas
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
