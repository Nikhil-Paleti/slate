//! Changing tasks: `slate edit`, the status shortcuts and `slate rm`.

use clap::Args;
use serde_json::{Map, Value, json};

use crate::out::{Done, Fail, table};
use crate::resolve;
use crate::tasks::{get, get_exact};
use crate::view::{self, Names};
use crate::{Ctx, dates};

#[derive(Debug, Args)]
pub struct EditArgs {
    /// Its id, like 7k3m9x2q, or the start of it.
    task: String,

    /// New title.
    #[arg(short, long)]
    title: Option<String>,

    /// backlog, todo, in_progress, done or canceled, or none to make it a
    /// note. A note that gets a status needs an estimate and a day (-e, --on).
    #[arg(long)]
    status: Option<String>,

    /// urgent, high, medium, low or none.
    #[arg(short, long)]
    priority: Option<String>,

    /// The deadline: today, fri, dec 24, 2026-12-24, or none to clear it.
    #[arg(long, value_name = "DAY")]
    due: Option<String>,

    /// How long it should take: 45m, 2h, 1h30, or none to clear it.
    #[arg(short, long, visible_alias = "est", value_name = "LENGTH")]
    estimate: Option<String>,

    /// The day to do it: today, fri, dec 24, or none to clear it.
    #[arg(long, value_name = "DAY")]
    on: Option<String>,

    /// The last day, for a task that takes several from its day on: fri,
    /// dec 24, or none for one day. --on alone moves it along.
    #[arg(long, value_name = "DAY")]
    until: Option<String>,

    /// The time to do it: 10:00, 3pm, or none to clear it. With no
    /// day set, it's today.
    #[arg(long, value_name = "TIME")]
    at: Option<String>,

    /// How it comes back once it's done: "every tue", "every mon and wed",
    /// every weekday, month or year (by its day), or never.
    #[arg(long, value_name = "HOW OFTEN")]
    repeat: Option<String>,

    /// A topic, or none.
    #[arg(long, alias = "project")]
    topic: Option<String>,

    #[command(flatten)]
    spaces: crate::spaces::Change,

    /// Add a label; repeat for more. Made if it doesn't exist.
    #[arg(short, long)]
    label: Vec<String>,

    /// Take a label off; repeat for more.
    #[arg(long, value_name = "LABEL")]
    unlabel: Vec<String>,

    #[command(flatten)]
    connect: crate::links::Connect,

    /// New description, in markdown.
    #[arg(short, long, conflicts_with = "editor")]
    description: Option<String>,

    /// Edit the description in $VISUAL or $EDITOR.
    #[arg(long)]
    editor: bool,

    /// Make it a note, like --status none. Its estimate, day and time stay.
    #[arg(long, conflicts_with_all = ["task_kind", "status"])]
    note: bool,

    /// Make a note a task, like --status todo.
    #[arg(long = "task", id = "task_kind")]
    task_kind: bool,
}

/// True for the words that clear a field.
fn clears(s: &str) -> bool {
    matches!(
        s.trim().to_ascii_lowercase().as_str(),
        "none" | "clear" | "no" | "-"
    )
}

/// A `--status`: one of the five, or null for none, which makes a note.
fn status(s: &str) -> Result<Value, Fail> {
    if clears(s) || s.trim().eq_ignore_ascii_case("note") {
        return Ok(Value::Null);
    }
    view::status(s)
        .map(|s| json!(s))
        .ok_or_else(|| Fail::new(format!("unknown status {s:?}")))
}

fn id(v: &Value) -> String {
    v["id"].as_str().unwrap_or_default().to_owned()
}

pub fn edit(ctx: &Ctx, a: EditArgs) -> Done {
    let task = get(ctx, &a.task)?;
    let task_id = id(&task);
    let today = dates::today();
    let connect = a.connect.find(ctx)?;
    connect.check(&task_id)?;
    let mut body = Map::new();

    if let Some(t) = &a.title {
        if t.trim().is_empty() {
            return Err("the title can't be empty".into());
        }
        body.insert("title".into(), json!(t.trim()));
    }
    if let Some(s) = &a.status {
        body.insert("status".into(), status(s)?);
    }
    if let Some(p) = &a.priority {
        let p = view::priority(p).ok_or_else(|| Fail::new(format!("unknown priority {p:?}")))?;
        body.insert("priority".into(), json!(p));
    }
    if let Some(d) = &a.due {
        let due = dates::flag(d, today)?;
        body.insert("due".into(), json!(due.map(|d| d.to_string())));
    }
    if let Some(e) = &a.estimate {
        body.insert("estimate".into(), crate::estimate::flag(e)?);
    }
    if let Some(d) = &a.on {
        let day = dates::flag(d, today)?;
        body.insert("do_on".into(), json!(day.map(|d| d.to_string())));
    }
    if let Some(d) = &a.until {
        let on = body.get("do_on").unwrap_or(&task["do_on"]).as_str();
        let day = dates::until_flag(d, on.and_then(|d| d.parse().ok()), today)?;
        body.insert("do_until".into(), json!(day.map(|d| d.to_string())));
    }
    if let Some(t) = &a.at {
        let at = dates::at_flag(t)?;
        if at.is_some() && a.on.is_none() && task["do_on"].is_null() {
            body.insert("do_on".into(), json!(today.to_string()));
        }
        body.insert("do_at".into(), json!(at));
    }

    if let Some(r) = &a.repeat {
        let on = body.get("do_on").unwrap_or(&task["do_on"]).as_str();
        let day = on.and_then(|d| d.parse().ok()).unwrap_or(today);
        body.insert("repeats".into(), dates::repeat_flag(r, day)?);
    }

    let topics = resolve::topics(ctx)?;
    if let Some(p) = &a.topic {
        let topic = if clears(p) {
            Value::Null
        } else {
            json!(id(resolve::pick_topic(&topics, p)?))
        };
        body.insert("topic_id".into(), topic);
    }
    if let Some(spaces) = a.spaces.apply(ctx, &task)? {
        body.insert("spaces".into(), spaces);
    }

    let labels = resolve::labels(ctx)?;
    // -l names no label has yet: made with the change, in one write.
    let mut new_labels: Vec<String> = Vec::new();
    if !a.label.is_empty() || !a.unlabel.is_empty() {
        let mut ids: Vec<String> = task["labels"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|l| l.as_str().map(str::to_owned))
            .collect();
        for name in &a.unlabel {
            let gone = resolve::label_ids(&labels, name);
            if gone.is_empty() {
                return Err(Fail::new(format!("no label {name:?}")));
            }
            ids.retain(|l| !gone.contains(l));
        }
        for name in &a.label {
            let found = resolve::label_ids(&labels, name);
            let label = match found.iter().find(|l| ids.contains(l)).or(found.first()) {
                Some(l) => l.clone(),
                None => {
                    let name = name.trim_start_matches('#').trim();
                    if name.is_empty() {
                        return Err("a label needs a name".into());
                    }
                    if !new_labels.iter().any(|n| n.eq_ignore_ascii_case(name)) {
                        new_labels.push(name.to_owned());
                    }
                    continue;
                }
            };
            if !ids.contains(&label) {
                ids.push(label);
            }
        }
        body.insert("labels".into(), json!(ids));
    }

    if a.note {
        body.insert("status".into(), Value::Null);
    } else if a.task_kind && a.status.is_none() && task["status"].is_null() {
        body.insert("status".into(), json!("todo"));
    }

    if let Some(d) = &a.description {
        body.insert("description".into(), json!(d));
    } else if a.editor {
        let old = task["description"].as_str().unwrap_or_default();
        let new = in_editor(old)?;
        if new != old {
            body.insert("description".into(), json!(new));
        }
    }

    if body.is_empty() && !connect.is_empty() {
        connect.save(ctx, &task_id)?;
        return show_row(
            ctx,
            "Updated",
            &get(ctx, &a.task)?,
            &labels,
            &topics,
            &connect.text(),
        );
    }
    if body.is_empty() {
        if a.editor {
            // They opened the editor and changed nothing.
            return show_row(ctx, "Unchanged", &task, &labels, &topics, "");
        }
        return Err(Fail::new(
            "nothing to change; pass a flag like --status done or -p high (see slate edit --help)",
        ));
    }
    let updated = if new_labels.is_empty() {
        ctx.api
            .patch(&format!("/api/v2/tasks/{task_id}"), &Value::Object(body))?
    } else {
        let saved = crate::save::with_new_labels(ctx, Some(&task_id), &body, &new_labels)?;
        connect.save(ctx, &task_id)?;
        // The new labels, for showing the row.
        let labels = resolve::labels(ctx)?;
        a.spaces.note_left(ctx, &saved)?;
        return show_row(ctx, "Updated", &saved, &labels, &topics, &connect.text());
    };
    connect.save(ctx, &task_id)?;
    a.spaces.note_left(ctx, &updated)?;
    show_row(ctx, "Updated", &updated, &labels, &topics, &connect.text())
}

fn show_row(
    ctx: &Ctx,
    verb: &str,
    task: &Value,
    labels: &[Value],
    topics: &[Value],
    more: &str,
) -> Done {
    let names = Names::new(labels, topics);
    let st = ctx.style;
    let today = dates::today();
    ctx.out.show(task, || {
        format!(
            "{verb} {}{more}",
            table(&[view::row(st, task, &names, today)])
        )
    });
    Ok(())
}

/// Opens `text` in the user's editor and returns what they saved.
fn in_editor(text: &str) -> Result<String, Fail> {
    let editor = ["VISUAL", "EDITOR"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .find(|e| !e.trim().is_empty())
        .unwrap_or_else(|| if cfg!(windows) { "notepad" } else { "vi" }.into());
    let path = std::env::temp_dir().join(format!(
        "slate-{}-{}.md",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default()
    ));
    std::fs::write(&path, text).map_err(|e| format!("writing {}: {e}", path.display()))?;
    let status = editor_command(&editor, &path).status();
    let read = std::fs::read_to_string(&path);
    let _ = std::fs::remove_file(&path);
    match status {
        Ok(s) if s.success() => {}
        Ok(_) => {
            return Err(Fail::new(format!(
                "{editor} quit with an error; nothing saved"
            )));
        }
        Err(e) => return Err(Fail::new(format!("couldn't start {editor}: {e}"))),
    }
    let new = read.map_err(|e| format!("reading the description back: {e}"))?;
    // Editors add a newline at the end; don't count that as a change.
    Ok(if new.trim_end() == text.trim_end() {
        text.to_owned()
    } else {
        new.trim_end().to_owned()
    })
}

/// `$EDITOR` can carry arguments (`code --wait`), so run it the way git does.
fn editor_command(editor: &str, path: &std::path::Path) -> std::process::Command {
    if cfg!(windows) {
        let mut words = editor.split_whitespace();
        let mut cmd = std::process::Command::new(words.next().unwrap_or("notepad"));
        cmd.args(words).arg(path);
        cmd
    } else {
        let mut cmd = std::process::Command::new("sh");
        cmd.arg("-c")
            .arg(format!("{editor} \"$@\""))
            .arg(editor)
            .arg(path);
        cmd
    }
}

/// `slate done`, `start`, `cancel` and `reopen`: set the status of one or
/// more tasks.
pub fn set_status(ctx: &Ctx, keys: &[String], status: &str) -> Done {
    change_each(ctx, keys, &json!({ "status": status }))
}

/// `slate skip`: leaves this turn of a repeating task out.
pub fn skip(ctx: &Ctx, keys: &[String]) -> Done {
    change_each(ctx, keys, &json!({ "skip": true }))
}

/// `slate archive` and `slate unarchive`. Archived tasks leave lists but
/// stay editable and searchable.
pub fn archive(ctx: &Ctx, keys: &[String], archive: bool) -> Done {
    let at = if archive {
        json!(now_ms())
    } else {
        Value::Null
    };
    change_each(ctx, keys, &json!({ "archived_at": at }))
}

/// Now in Unix milliseconds.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

/// `slate start`: in progress, with an estimate if given, and on today if
/// it has no day.
pub fn start(ctx: &Ctx, keys: &[String], estimate: Option<&str>) -> Done {
    let mut changed = Vec::new();
    for key in keys {
        let task = get(ctx, key)?;
        let mut body = json!({ "status": "in_progress" });
        // Starting it is planning it for today.
        if task["do_on"].is_null() {
            body["do_on"] = json!(dates::today().to_string());
        }
        if let Some(e) = estimate {
            body["estimate"] = json!(crate::estimate::minutes(e)?);
        }
        changed.push(
            ctx.api
                .patch(&format!("/api/v2/tasks/{}", id(&task)), &body)?,
        );
    }
    show_changed(ctx, changed)
}

/// `slate reopen`: back to Todo, or to Backlog when it has no plan, since
/// Todo needs one.
pub fn reopen(ctx: &Ctx, keys: &[String]) -> Done {
    let mut changed = Vec::new();
    for key in keys {
        let task = get(ctx, key)?;
        let status = if task["estimate"].is_null() || task["do_on"].is_null() {
            "backlog"
        } else {
            "todo"
        };
        let body = json!({ "status": status });
        changed.push(
            ctx.api
                .patch(&format!("/api/v2/tasks/{}", id(&task)), &body)?,
        );
    }
    show_changed(ctx, changed)
}

/// `slate est 7k3m 1h30`.
pub fn estimate(ctx: &Ctx, key: &str, length: &str) -> Done {
    let task = get(ctx, key)?;
    let body = json!({ "estimate": crate::estimate::flag(length)? });
    let changed = ctx
        .api
        .patch(&format!("/api/v2/tasks/{}", id(&task)), &body)?;
    show_changed(ctx, vec![changed])
}

/// Applies the same change to each task and shows them.
fn change_each(ctx: &Ctx, keys: &[String], body: &Value) -> Done {
    let mut changed = Vec::new();
    for key in keys {
        let task = get(ctx, key)?;
        let updated = ctx
            .api
            .patch(&format!("/api/v2/tasks/{}", id(&task)), body)?;
        changed.push(updated);
    }
    show_changed(ctx, changed)
}

fn show_changed(ctx: &Ctx, changed: Vec<Value>) -> Done {
    let found = json!({ "tasks": changed });
    let st = ctx.style;
    let today = dates::today();
    // Names only matter for labels and topics, which the row shows; one
    // lookup covers every task.
    let names = Names::new(&resolve::labels(ctx)?, &resolve::topics(ctx)?);
    ctx.out.show(&found, || {
        let rows: Vec<Vec<String>> = changed
            .iter()
            .map(|i| view::row(st, i, &names, today))
            .collect();
        table(&rows)
    });
    Ok(())
}

#[derive(Debug, Args)]
pub struct RmArgs {
    /// Their whole ids, like 7k3m9x2q; the start of one isn't enough here.
    #[arg(required = true)]
    tasks: Vec<String>,

    /// Don't ask first.
    #[arg(short, long)]
    yes: bool,
}

/// `slate rm`: deletes tasks, asking first on a terminal.
pub fn rm(ctx: &Ctx, a: RmArgs) -> Done {
    let tasks = a
        .tasks
        .iter()
        .map(|k| get_exact(ctx, k))
        .collect::<Result<Vec<_>, _>>()?;
    if !a.yes {
        let named: Vec<String> = tasks
            .iter()
            .map(|i| {
                format!(
                    "  {}  {}\n",
                    i["short_id"].as_str().unwrap_or_default(),
                    i["title"].as_str().unwrap_or_default()
                )
            })
            .collect();
        let what = match tasks.len() {
            1 => "it".to_owned(),
            n => format!("these {n}"),
        };
        crate::out::confirm(
            "slate rm",
            &format!(
                "{}Delete {what}? slate restore brings back what you delete.",
                named.concat()
            ),
        )?;
    }
    let mut gone = Vec::new();
    for i in &tasks {
        ctx.api.delete(&format!("/api/v2/tasks/{}", id(i)))?;
        gone.push(i["short_id"].clone());
    }
    let found = json!({ "deleted": gone });
    ctx.out.show(&found, || {
        let keys: Vec<&str> = gone.iter().filter_map(Value::as_str).collect();
        format!("Deleted {}", keys.join(", "))
    });
    Ok(())
}

/// `slate restore`: brings deleted tasks back, by the ids they had.
pub fn restore(ctx: &Ctx, keys: &[String]) -> Done {
    let mut back = Vec::new();
    for key in keys {
        ctx.api
            .tool("delete_task", &json!({ "id": key, "restore": true }))?;
        back.push(get_exact(ctx, key)?);
    }
    show_changed(ctx, back)
}

#[derive(Debug, Args)]
pub struct MoveArgs {
    /// Its id, like 7k3m9x2q, or the start of it.
    task: String,

    /// The task to put it right before: one with the same status.
    #[arg(
        long,
        value_name = "TASK",
        required_unless_present = "after",
        conflicts_with = "after"
    )]
    before: Option<String>,

    /// The task to put it right after.
    #[arg(long, value_name = "TASK")]
    after: Option<String>,

    /// Move a note on the Notes page, which keeps its own order of every
    /// note, instead of in its topic.
    #[arg(long)]
    notes: bool,
}

/// `slate move`.
pub fn place(ctx: &Ctx, a: MoveArgs) -> Done {
    let short = |key: &str| get(ctx, key).map(|t| t["short_id"].clone());
    let id = short(&a.task)?;
    let mut args = json!({ "id": id });
    for (way, given) in [("before", &a.before), ("after", &a.after)] {
        if let Some(other) = given {
            let way = if a.notes {
                format!("notes_{way}")
            } else {
                way.to_owned()
            };
            args[way] = short(other)?;
        }
    }
    ctx.api.tool("update_task", &args)?;
    show_changed(ctx, vec![get(ctx, id.as_str().unwrap_or_default())?])
}
