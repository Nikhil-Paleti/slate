//! `slate canvas`: a topic's or a space's canvas as an outline, its cards
//! and its frames. It runs the tools agents use, which find a free place
//! for each card, so nothing here takes coordinates.

use clap::{Args, Subcommand};
use serde_json::{Value, json};

use crate::Ctx;
use crate::look::{HUES, hue};
use crate::out::{Done, Fail, Style, table};
use crate::{tasks, view};

/// Whose canvas: a topic's or a space's.
#[derive(Debug, Args)]
#[group(required = true, multiple = false)]
pub struct Whose {
    /// A topic's name, or the start of it.
    #[arg(short, long)]
    topic: Option<String>,
    /// A space's name, or the start of it.
    #[arg(short, long, alias = "area", short_alias = 'a')]
    space: Option<String>,
}

/// Whose canvas, or the card's own topic's or space's.
#[derive(Debug, Args)]
#[group(multiple = false)]
pub struct Other {
    /// Another topic's canvas. Default: the task's own topic's or space's.
    #[arg(short, long)]
    topic: Option<String>,
    /// Another space's canvas.
    #[arg(short, long, alias = "area", short_alias = 'a')]
    space: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Show a canvas: its frames with their cards, then the other cards
    /// and the links: slate canvas show -t kitchen
    Show(Whose),
    /// Put a card on a canvas, or move it: slate canvas put 7k3m --frame Now
    Put {
        /// The task's or note's id, like 7k3m9x2q, or the start of it.
        task: String,
        #[command(flatten)]
        on: Other,
        /// Beside this card, and in its frame.
        #[arg(long, value_name = "TASK", conflicts_with = "frame")]
        near: Option<String>,
        /// In this frame. In a lane it takes the lane's status.
        #[arg(long)]
        frame: Option<String>,
        /// Out of the frame it's in.
        #[arg(long, conflicts_with_all = ["near", "frame"])]
        out: bool,
    },
    /// Take a card off a canvas it doesn't live on.
    Off {
        /// The task's or note's id, like 7k3m9x2q, or the start of it.
        task: String,
        #[command(flatten)]
        on: Other,
    },
    /// Draw, change or remove a frame.
    #[command(subcommand)]
    Frame(FrameCommand),
}

#[derive(Debug, Args)]
pub struct Look {
    /// Its tint, or none.
    #[arg(long, ignore_case = true, value_parser = HUES)]
    color: Option<String>,
    /// Tie it to a status, like a board column: a card put in it takes that
    /// status. none for a plain frame.
    #[arg(long, value_name = "STATUS")]
    lane: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum FrameCommand {
    /// Draw a frame, around cards if you name some:
    /// slate canvas frame add Now 7k3m q4vn -t kitchen
    Add {
        /// Its title.
        name: String,
        /// Ids of tasks and notes to put in it.
        tasks: Vec<String>,
        #[command(flatten)]
        on: Whose,
        #[command(flatten)]
        look: Look,
    },
    /// Change a frame's title, color or lane.
    Edit {
        /// Its title now.
        frame: String,
        #[command(flatten)]
        on: Whose,
        /// New title.
        #[arg(long)]
        name: Option<String>,
        #[command(flatten)]
        look: Look,
    },
    /// Remove a frame. Its cards stay where they are.
    #[command(visible_alias = "delete")]
    Rm {
        /// Its title.
        frame: String,
        #[command(flatten)]
        on: Whose,
    },
    /// Draw a removed frame again.
    Restore {
        /// The title it had.
        frame: String,
        #[command(flatten)]
        on: Whose,
    },
}

/// Sets what was given in `args`, leaving out the rest.
fn put(args: &mut Value, name: &str, given: Option<impl Into<Value>>) {
    if let Some(v) = given {
        args[name] = v.into();
    }
}

impl Look {
    fn put_in(self, args: &mut Value) -> Result<(), Fail> {
        put(args, "color", self.color.as_deref().map(hue));
        if let Some(l) = self.lane {
            args["lane"] = match l.as_str() {
                "none" => Value::Null,
                word => json!(
                    view::status(word)
                        .ok_or_else(|| Fail::new(format!("unknown status {word:?}")))?
                ),
            };
        }
        Ok(())
    }
}

/// A task's short id, from any of its ids or the start of one.
fn short(ctx: &Ctx, key: &str) -> Result<Value, Fail> {
    Ok(tasks::get(ctx, key)?["short_id"].clone())
}

pub fn run(ctx: &Ctx, cmd: Command) -> Done {
    let mut args = json!({});
    let (tool, topic, space) = match cmd {
        Command::Show(w) => ("get_canvas", w.topic, w.space),
        Command::Put {
            task,
            on,
            near,
            frame,
            out,
        } => {
            args["task"] = short(ctx, &task)?;
            put(&mut args, "near", near.map(|n| short(ctx, &n)).transpose()?);
            put(&mut args, "frame", frame);
            put(&mut args, "out_of_frame", out.then_some(true));
            ("place_on_canvas", on.topic, on.space)
        }
        Command::Off { task, on } => {
            args["task"] = short(ctx, &task)?;
            ("remove_from_canvas", on.topic, on.space)
        }
        Command::Frame(FrameCommand::Add {
            name,
            tasks,
            on,
            look,
        }) => {
            args["name"] = json!(name);
            args["tasks"] = tasks
                .iter()
                .map(|t| short(ctx, t))
                .collect::<Result<_, _>>()?;
            look.put_in(&mut args)?;
            ("create_frame", on.topic, on.space)
        }
        Command::Frame(FrameCommand::Edit {
            frame,
            on,
            name,
            look,
        }) => {
            args["frame"] = json!(frame);
            put(&mut args, "name", name);
            look.put_in(&mut args)?;
            ("update_frame", on.topic, on.space)
        }
        Command::Frame(FrameCommand::Rm { frame, on }) => {
            args["frame"] = json!(frame);
            ("delete_frame", on.topic, on.space)
        }
        Command::Frame(FrameCommand::Restore { frame, on }) => {
            args["frame"] = json!(frame);
            args["restore"] = json!(true);
            ("delete_frame", on.topic, on.space)
        }
    };
    put(&mut args, "topic", topic);
    put(&mut args, "space", space);
    let canvas = ctx.api.tool(tool, &args)?;
    ctx.out.show(&canvas, || text(ctx.style, &canvas));
    Ok(())
}

/// The outline as text: each frame with its cards, the cards in none, then
/// the links.
fn text(st: Style, canvas: &Value) -> String {
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let word = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let cards = |cards: &Value| -> String {
        let rows: Vec<Vec<String>> = list(cards)
            .iter()
            .map(|k| {
                let what = match k["status"].as_str() {
                    Some(s) => view::status_name(s).to_owned(),
                    None => "note".into(),
                };
                let home = match k["lives_in"].as_str() {
                    Some(h) => format!("in {h}"),
                    None => String::new(),
                };
                vec![
                    format!("  {}", word(&k["task"])),
                    word(&k["title"]),
                    st.dim(&what),
                    st.dim(&home),
                ]
            })
            .collect();
        table(&rows)
    };
    let mut parts = Vec::new();
    for f in list(&canvas["frames"]) {
        let mut head = st.bold(&word(&f["name"]));
        if let Some(l) = f["lane"].as_str() {
            head.push_str(&st.dim(&format!("  {} lane", view::status_name(l))));
        }
        parts.push(match cards(&f["cards"]) {
            c if c.is_empty() => head,
            c => format!("{head}\n{c}"),
        });
    }
    let loose = cards(&canvas["cards"]);
    if !loose.is_empty() {
        parts.push(if parts.is_empty() {
            loose
        } else {
            format!("{}\n{loose}", st.bold("No frame"))
        });
    }
    let links: Vec<String> = list(&canvas["links"])
        .iter()
        .map(|l| {
            let (from, kind, to) = (word(&l["from"]), word(&l["kind"]), word(&l["to"]));
            format!("  {from} {kind} {to}")
        })
        .collect();
    if !links.is_empty() {
        parts.push(format!("{}\n{}", st.bold("Links"), links.join("\n")));
    }
    if parts.is_empty() {
        return "Nothing on it yet.".into();
    }
    parts.join("\n\n")
}
