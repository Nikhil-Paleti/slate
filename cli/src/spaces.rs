//! `slate spaces` and `slate space add|show|start|park|close|edit|week`.
//!
//! A space is a part of life that keeps going (Home, Rust). Any
//! number can be active; new ones start as someday.

use clap::{Args, Subcommand};
use serde_json::{Map, Value, json};

use crate::habits::valid_icon;
use crate::look::{HUES, hue};
use crate::out::{Done, Fail, Style, table};
use crate::resolve::{enc, squash};
use crate::time::length;
use crate::{Ctx, order};

#[derive(Debug, Args)]
pub struct ListArgs {
    /// Closed spaces too.
    #[arg(short, long)]
    all: bool,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Add a space. It starts as someday unless --active.
    Add {
        /// Its name.
        name: String,
        #[command(flatten)]
        about: About,
        /// Make it active now.
        #[arg(long)]
        active: bool,
        /// Spaces had keys once; one given is ignored.
        #[arg(short, long, hide = true)]
        key: Option<String>,
    },
    /// Show one space: why, next step, tasks and time.
    Show {
        /// Its name, or the start of it.
        space: String,
    },
    /// Make a space active, a closed one too.
    #[command(visible_alias = "reopen")]
    Start {
        /// Its name, or the start of it.
        space: String,
    },
    /// Park a space for someday.
    Park {
        /// Its name, or the start of it.
        space: String,
    },
    /// Close a space you're done with. What's also in another open space
    /// stays there.
    #[command(alias = "archive")]
    Close {
        /// Its name, or the start of it.
        space: String,
    },
    /// Change a space: slate space edit home --name House --color teal
    Edit {
        /// Its name, or the start of it.
        space: String,
        /// New name.
        #[arg(long)]
        name: Option<String>,
        #[command(flatten)]
        about: About,
    },
    /// Delete a space (asks first unless --yes); restore undoes it. Say
    /// where its work goes: slate space rm Home --move-to Garden, or
    /// --with-everything
    #[command(visible_alias = "delete")]
    Rm(RmArgs),
    /// Bring a deleted space back, with its work as it was. What was moved
    /// again since stays where it is.
    Restore {
        /// Its whole name.
        space: String,
    },
    #[command(hide = true)]
    Budget(crate::gone::Args),
    #[command(hide = true)]
    Rename(crate::gone::Args),
    /// Time on each space over the last seven days.
    Week,
}

/// What `add` and `edit` can say about a space.
#[derive(Debug, Args)]
pub struct About {
    /// One line on why it matters to you.
    #[arg(short, long)]
    why: Option<String>,
    /// Its description, in markdown.
    #[arg(short = 'd', long, visible_alias = "notes")]
    description: Option<String>,
    /// The color it gives the app: blue, orange, teal, amber, purple, pink,
    /// green, red, gray, or none.
    #[arg(long, ignore_case = true, hide_possible_values = true, value_parser = HUES)]
    color: Option<String>,
    /// Its icon in the app, like book, dumbbell or music, or none.
    #[arg(long)]
    icon: Option<String>,
}

impl About {
    /// The fields given, as the API takes them.
    fn fields(self) -> Result<Map<String, Value>, Fail> {
        let word = |w: String| match w.trim().to_ascii_lowercase() {
            w if w == "none" => String::new(),
            w => w,
        };
        let mut body = Map::new();
        if let Some(w) = self.why {
            body.insert("why".into(), json!(w.trim()));
        }
        if let Some(d) = self.description {
            body.insert("notes".into(), json!(d));
        }
        if let Some(c) = self.color {
            body.insert("color".into(), json!(hue(&c)));
        }
        if let Some(i) = self.icon.map(word) {
            if !i.is_empty() && !valid_icon(&i) {
                return Err(Fail::new(format!(
                    "{i:?} isn't an icon name; use lowercase letters, digits and -, like book"
                )));
            }
            body.insert("icon".into(), json!(i));
        }
        Ok(body)
    }
}

pub fn all(ctx: &Ctx) -> Result<Vec<Value>, Fail> {
    let found = ctx.api.get("/api/v2/spaces")?;
    Ok(found["spaces"].as_array().cloned().unwrap_or_default())
}

/// Picks a space by its whole name without spaces, else the start of
/// one, as topics are picked.
pub fn pick<'a>(spaces: &'a [Value], name: &str) -> Result<&'a Value, Fail> {
    let want = squash(name);
    let named = |i: &&Value| i["name"].as_str().map(squash).unwrap_or_default();
    let exact: Vec<&Value> = spaces.iter().filter(|i| named(i) == want).collect();
    let found: Vec<&Value> = if exact.is_empty() && !want.is_empty() {
        spaces
            .iter()
            .filter(|i| named(i).starts_with(&want))
            .collect()
    } else {
        exact
    };
    match found.as_slice() {
        [one] => Ok(one),
        [] => Err(Fail::new(format!(
            "no space {name:?}; slate spaces lists them"
        ))),
        many => Err(Fail::new(format!(
            "{name:?} could be {}; say more",
            many.iter()
                .filter_map(|i| i["name"].as_str())
                .collect::<Vec<_>>()
                .join(" or ")
        ))),
    }
}

#[derive(Debug, Args)]
pub struct RmArgs {
    /// Its whole name; the start of it isn't enough here.
    space: String,
    /// The space its topics, tasks, notes and habits go to. What's in
    /// another space too just stays there.
    #[arg(
        long,
        value_name = "SPACE",
        conflicts_with = "with_everything",
        required_unless_present = "with_everything"
    )]
    move_to: Option<String>,
    /// Delete the topics, tasks and notes that are only in this space too.
    #[arg(long)]
    with_everything: bool,
    /// Don't ask first.
    #[arg(short, long)]
    yes: bool,
}

/// Which spaces, for `edit`: the whole list, or changes to it.
#[derive(Debug, Args)]
pub struct Change {
    /// Put it in these spaces instead; repeat for more, the main one first.
    #[arg(
        short = 's',
        long = "space",
        value_name = "SPACE",
        aliases = ["area", "interest"],
        short_aliases = ['a', 'i']
    )]
    set: Vec<String>,

    /// Put it in one more space; repeat for more.
    #[arg(long, value_name = "SPACE", alias = "add-area")]
    add_space: Vec<String>,

    /// Take it out of a space; repeat for more.
    #[arg(long, value_name = "SPACE", alias = "remove-area")]
    remove_space: Vec<String>,
}

impl Change {
    /// The new `spaces` for `item`, or `None` when no flag was given.
    pub fn apply(&self, ctx: &Ctx, item: &Value) -> Result<Option<Value>, Fail> {
        if self.set.is_empty() && self.add_space.is_empty() && self.remove_space.is_empty() {
            return Ok(None);
        }
        let mut ids = if self.set.is_empty() {
            strings(&item["spaces"])
        } else {
            ids(ctx, &self.set)?
        };
        for id in self::ids(ctx, &self.add_space)? {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        let gone = self::ids(ctx, &self.remove_space)?;
        ids.retain(|i| !gone.contains(i));
        Ok(Some(json!(ids)))
    }

    /// Says so on stderr when a removed space is still there: the topic of
    /// `saved` is in it.
    pub fn note_left(&self, ctx: &Ctx, saved: &Value) -> Result<(), Fail> {
        let left = strings(&saved["spaces"]);
        for name in &self.remove_space {
            if left.contains(&ids(ctx, std::slice::from_ref(name))?.concat()) {
                eprintln!("Still in {name}: its topic is in that space");
            }
        }
        Ok(())
    }
}

fn strings(list: &Value) -> Vec<String> {
    serde_json::from_value(list.clone()).unwrap_or_default()
}

/// The space ids for some `--space` flags, in order, each once. One of them
/// can be none, clear, no or - for no space at all.
pub fn ids(ctx: &Ctx, names: &[String]) -> Result<Vec<String>, Fail> {
    let mut out: Vec<String> = Vec::new();
    if names.is_empty() {
        return Ok(out);
    }
    let spaces = all(ctx)?;
    for name in names.iter().filter(|n| !is_none(n)) {
        let id = pick(&spaces, name)?["id"].as_str().unwrap_or_default();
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

/// The one space a habit's `--space` flag names: its id, or null for none,
/// clear, no or -.
pub fn flag(ctx: &Ctx, name: &str) -> Result<Value, Fail> {
    if is_none(name) {
        return Ok(Value::Null);
    }
    let spaces = all(ctx)?;
    Ok(pick(&spaces, name)?["id"].clone())
}

fn state_cell(st: Style, s: &str) -> String {
    match s {
        "active" => st.blue(s),
        "someday" => st.yellow(s),
        "archived" => st.dim("closed"),
        _ => st.dim(s),
    }
}

fn next_cell(i: &Value) -> Option<String> {
    let n = &i["next_task"];
    let title = n["title"].as_str()?;
    Some(match n["short_id"].as_str() {
        Some(id) => format!("{id} {title}"),
        None => title.to_owned(),
    })
}

pub fn list(ctx: &Ctx, a: ListArgs) -> Done {
    let mut spaces = all(ctx)?;
    if !a.all {
        spaces.retain(|i| i["state"] != "archived");
    }
    let st = ctx.style;
    let found = json!({ "spaces": spaces });
    ctx.out.show(&found, || {
        if spaces.is_empty() {
            return "No spaces. Add one: slate space add 'Rust'".into();
        }
        let rows: Vec<Vec<String>> = spaces
            .iter()
            .map(|i| {
                let week = i["time"]["week_ms"].as_i64().unwrap_or(0);
                vec![
                    st.bold(i["name"].as_str().unwrap_or_default()),
                    state_cell(st, i["state"].as_str().unwrap_or_default()),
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
        Command::Add {
            name,
            about,
            active,
            ..
        } => add(ctx, &name, about, active),
        Command::Show { space } => show(ctx, &space),
        Command::Start { space } => set_state(ctx, &space, "active"),
        Command::Park { space } => set_state(ctx, &space, "someday"),
        Command::Close { space } => set_state(ctx, &space, "archived"),
        Command::Edit { space, name, about } => edit(ctx, &space, name, about),
        Command::Rm(a) => rm(ctx, a),
        Command::Restore { space } => restore(ctx, &space),
        Command::Budget(_) => crate::gone::hours(),
        Command::Rename(_) => crate::gone::rename_space(),
        Command::Week => week(ctx),
    }
}

fn add(ctx: &Ctx, name: &str, about: About, active: bool) -> Done {
    let name = name.trim();
    if name.is_empty() {
        return Err("the space needs a name".into());
    }
    let existing = all(ctx)?;
    if existing.iter().any(|i| {
        i["name"]
            .as_str()
            .is_some_and(|n| n.eq_ignore_ascii_case(name))
    }) {
        return Err(Fail::new(format!("there's already a space {name:?}")));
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
    for (k, v) in about.fields()? {
        body[k] = v;
    }
    let made = ctx.api.post("/api/v2/spaces", &body)?;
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

/// `slate space rm`. The server moves or deletes what's in it, in one write.
fn rm(ctx: &Ctx, a: RmArgs) -> Done {
    let spaces = all(ctx)?;
    let name = |s: &Value| s["name"].as_str().unwrap_or_default().to_owned();
    let gone = spaces
        .iter()
        .find(|s| s["id"] == a.space.as_str() || squash(&name(s)) == squash(&a.space))
        .ok_or_else(|| {
            Fail::new(format!(
                "no space is named {:?}, in full; slate spaces lists them",
                a.space
            ))
        })?;
    let to = a.move_to.as_deref().map(|n| pick(&spaces, n)).transpose()?;
    if to.is_some_and(|t| t["id"] == gone["id"]) {
        return Err(Fail::new("--move-to needs another space"));
    }
    let st = ctx.style;
    let (args, goes) = match to {
        Some(to) => (
            json!({ "space": gone["id"], "move_to": to["id"] }),
            format!("its work goes to {}", st.bold(&name(to))),
        ),
        None => (
            json!({ "space": gone["id"], "delete_contents": true }),
            "the work that was only in it goes too".to_owned(),
        ),
    };
    let named = st.bold(&name(gone));
    if !a.yes {
        crate::out::confirm(
            "slate space rm",
            &format!("Delete the space {named}? {goes}."),
        )?;
    }
    let done = ctx.api.tool("remove_space", &args)?;
    ctx.out.show(&done, || {
        let undo = format!("slate space restore {:?} undoes it.", name(gone));
        format!("Deleted {named}: {goes}. {undo}")
    });
    Ok(())
}

/// `slate space restore`.
fn restore(ctx: &Ctx, space: &str) -> Done {
    let args = json!({ "space": space, "restore": true });
    let back = ctx.api.tool("remove_space", &args)?;
    let st = ctx.style;
    ctx.out.show(&back, || {
        let name = st.bold(back["name"].as_str().unwrap_or_default());
        let left: Vec<&str> = back["left"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        match left.is_empty() {
            true => format!("Restored {name} with its work"),
            false => format!(
                "Restored {name}. Moved since, so left where it is: {}",
                left.join(", ")
            ),
        }
    });
    Ok(())
}

fn patch(ctx: &Ctx, space: &str, body: Map<String, Value>) -> Result<Value, Fail> {
    let spaces = all(ctx)?;
    let found = pick(&spaces, space)?;
    let id = found["id"].as_str().unwrap_or_default();
    Ok(ctx
        .api
        .patch(&format!("/api/v2/spaces/{}", enc(id)), &Value::Object(body))?)
}

fn set_state(ctx: &Ctx, space: &str, state: &str) -> Done {
    let mut body = Map::new();
    body.insert("state".into(), json!(state));
    let updated = patch(ctx, space, body)?;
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

fn edit(ctx: &Ctx, space: &str, name: Option<String>, about: About) -> Done {
    let mut body = about.fields()?;
    if let Some(n) = name {
        if n.trim().is_empty() {
            return Err("the name can't be empty".into());
        }
        body.insert("name".into(), json!(n.trim()));
    }
    if body.is_empty() {
        return Err("nothing to change; pass --name, --why, -d, --color or --icon".into());
    }
    let updated = patch(ctx, space, body)?;
    let st = ctx.style;
    ctx.out.show(&updated, || {
        format!(
            "Updated {}",
            st.bold(updated["name"].as_str().unwrap_or_default())
        )
    });
    Ok(())
}

fn show(ctx: &Ctx, space: &str) -> Done {
    let spaces = all(ctx)?;
    let mut i = pick(&spaces, space)?.clone();
    let id = i["id"].as_str().unwrap_or_default().to_owned();
    i["note_list"] = json!(crate::notes::notes_of(ctx, "space", &id)?);
    let i = &i;
    let st = ctx.style;
    ctx.out.show(i, || {
        let mut lines = vec![format!(
            "{}  {}",
            st.bold(i["name"].as_str().unwrap_or_default()),
            state_cell(st, i["state"].as_str().unwrap_or_default())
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
        for (label, key) in [("Topics", "topics"), ("Habits", "habits")] {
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

/// Time on each active or someday space with any this week, most first.
fn week(ctx: &Ctx) -> Done {
    let mut spaces = all(ctx)?;
    spaces.retain(|i| i["state"] != "archived");
    let ms = |i: &Value| i["time"]["week_ms"].as_i64().unwrap_or(0);
    spaces.sort_by_key(|i| std::cmp::Reverse(ms(i)));
    let total: i64 = spaces.iter().map(ms).sum();
    let most = spaces.first().map(ms).unwrap_or(0).max(1);
    let st = ctx.style;
    let found = json!({ "spaces": spaces, "total_ms": total });
    ctx.out.show(&found, || {
        if total == 0 {
            return "No time on spaces in the last seven days.".into();
        }
        let mut rows: Vec<Vec<String>> = spaces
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
