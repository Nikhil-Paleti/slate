//! Task commands: `slate ls` and friends.

use clap::Args;
use serde_json::{Value, json};

use crate::out::{Done, Fail, table};
use crate::quickadd;
use crate::resolve::{self, enc};
use crate::view::{self, Names};
use crate::{Ctx, dates, plan};

/// Statuses `slate ls` shows unless told otherwise.
const OPEN: &str = "backlog,todo,in_progress";

#[derive(Debug, Args)]
pub struct LsArgs {
    /// Statuses, comma separated: todo,in_progress, or note. Default: notes
    /// and every task not done or canceled.
    #[arg(long, value_delimiter = ',', conflicts_with_all = ["all", "notes"])]
    status: Vec<String>,

    /// Include done and canceled tasks.
    #[arg(short, long)]
    all: bool,

    /// urgent, high, medium, low or none.
    #[arg(short, long)]
    priority: Option<String>,

    /// Only tasks with this label.
    #[arg(short, long)]
    label: Option<String>,

    /// Only tasks in this topic.
    #[arg(long, alias = "project", conflicts_with = "no_space")]
    topic: Option<String>,

    /// Only tasks in this space, or `all` for every one.
    #[arg(short, long, aliases = ["area", "interest"], conflicts_with = "no_space")]
    space: Option<String>,

    /// Only tasks with no topic and no space.
    #[arg(long, aliases = ["no-area", "inbox"])]
    no_space: bool,

    /// Due on or before this day: today, fri, dec 24, 2026-12-24.
    #[arg(long, value_name = "DAY")]
    due: Option<String>,

    /// Set to work on on or before this day: today, fri, dec 24.
    #[arg(long, value_name = "DAY")]
    on: Option<String>,

    /// Only open tasks that lack an estimate or a day.
    #[arg(long, alias = "unestimated")]
    needs_plan: bool,

    /// Subtasks of this task (7k3m).
    #[arg(long, value_name = "TASK", conflicts_with = "top")]
    parent: Option<String>,

    /// Leave subtasks out.
    #[arg(long)]
    top: bool,

    /// Words that must all be in the title or description.
    #[arg(short, long)]
    query: Option<String>,

    /// Only archived tasks (archived themselves, or with their topic,
    /// parent or space).
    #[arg(long, conflicts_with = "with_archived")]
    archived: bool,

    /// Archived tasks too.
    #[arg(long)]
    with_archived: bool,

    /// priority (default), due, do_on, updated, created or manual (board order).
    #[arg(long)]
    sort: Option<String>,

    /// At most this many.
    #[arg(short = 'n', long)]
    limit: Option<usize>,

    /// Only notes: links, ideas and things to keep.
    #[arg(long, conflicts_with = "tasks")]
    notes: bool,

    /// Only tasks, no notes.
    #[arg(long)]
    tasks: bool,
}

impl LsArgs {
    /// Whether notes are listed too. Not with a filter on what only tasks
    /// have.
    fn with_notes(&self) -> bool {
        let of_tasks = self.priority.is_some()
            || self.due.is_some()
            || self.on.is_some()
            || self.needs_plan
            || self.parent.is_some();
        !self.tasks && !of_tasks && self.status.is_empty()
    }
}

/// A status as the list takes it: `none` is a note.
fn list_status(word: &str) -> Result<&'static str, Fail> {
    if ["note", "notes", "none"]
        .iter()
        .any(|n| word.trim().eq_ignore_ascii_case(n))
    {
        return Ok("none");
    }
    view::status(word).ok_or_else(|| Fail::new(format!("unknown status {word:?}")))
}

/// The task's row id, from any of its ids.
pub fn task_id(ctx: &Ctx, key: &str) -> Result<String, Fail> {
    let task = get(ctx, key)?;
    Ok(task["id"].as_str().unwrap_or_default().to_owned())
}

/// One task, with its subtasks under `children`. `key` is its short id
/// (7k3m9x2q), an old one (PER-12), or the start of a short id that only
/// this task's has.
pub fn get(ctx: &Ctx, key: &str) -> Result<Value, Fail> {
    match get_exact(ctx, key) {
        Err(f) if f.code == "not_found" => match by_start(ctx, key)? {
            Some(id) => get_exact(ctx, &id),
            None => Err(f),
        },
        found => found,
    }
}

/// Like [`get`], but never by the start of an id: for deleting.
pub fn get_exact(ctx: &Ctx, key: &str) -> Result<Value, Fail> {
    ctx.api
        .get(&format!("/api/v2/tasks/{}", enc(key.trim())))
        .map_err(|e| match e {
            crate::api::Error::Api {
                status: 404, code, ..
            } if code == "not_found" => Fail {
                code: "not_found",
                message: format!("no task {key}"),
                exit: crate::out::EXIT_FAILED,
            },
            e => e.into(),
        })
}

/// The one task whose short id starts with `key`, archived ones and notes
/// too. Several is an error that names them.
fn by_start(ctx: &Ctx, key: &str) -> Result<Option<String>, Fail> {
    let Some(start) = slate_core::short_id::read_start(key) else {
        return Ok(None);
    };
    let found = ctx
        .api
        .get("/api/v2/tasks?notes=include&archived=include&sort=updated")?;
    let id = |t: &Value| t["short_id"].as_str().unwrap_or_default().to_owned();
    let those: Vec<&Value> = found["tasks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| id(t).starts_with(&start))
        .collect();
    match those.as_slice() {
        [] => Ok(None),
        [one] => Ok(Some(id(one))),
        many => {
            let named: Vec<String> = many
                .iter()
                .take(5)
                .map(|t| format!("{} {}", id(t), t["title"].as_str().unwrap_or_default()))
                .collect();
            Err(Fail::new(format!(
                "{key} starts more than one id; type more of it: {}{}",
                named.join(", "),
                if many.len() > 5 { ", …" } else { "" }
            )))
        }
    }
}

pub fn ls(ctx: &Ctx, a: LsArgs) -> Done {
    let mut q: Vec<(&str, String)> = Vec::new();
    if a.archived {
        q.push(("archived", "only".into()));
    } else if a.with_archived {
        q.push(("archived", "include".into()));
    }
    let mut status = a
        .status
        .iter()
        .map(|s| list_status(s))
        .collect::<Result<Vec<_>, _>>()?;
    if !a.all && !a.notes {
        if status.is_empty() {
            status.push(OPEN);
            if a.with_notes() {
                status.push("none");
            }
        }
        q.push(("status", status.join(",")));
    }
    if a.notes {
        q.push(("notes", "only".into()));
    } else if a.with_notes() || status.contains(&"none") {
        q.push(("notes", "include".into()));
    }
    if let Some(p) = &a.priority {
        let p = view::priority(p).ok_or_else(|| Fail::new(format!("unknown priority {p:?}")))?;
        q.push(("priority", p.to_string()));
    }
    if let Some(d) = &a.due {
        let day = dates::flag(d, dates::today())?.ok_or("--due needs a day")?;
        q.push(("due_before", day.to_string()));
    }
    if let Some(d) = &a.on {
        let day = dates::flag(d, dates::today())?.ok_or("--on needs a day")?;
        q.push(("do_on_before", day.to_string()));
    }
    if a.needs_plan {
        q.push(("needs_plan", "true".into()));
    }
    if let Some(name) = a.space.as_deref().filter(|n| *n != "all") {
        let spaces = crate::spaces::all(ctx)?;
        let id = crate::spaces::pick(&spaces, name)?["id"].as_str();
        q.push(("space", id.unwrap_or_default().to_owned()));
    }
    if a.no_space {
        q.push(("no_space", "true".into()));
    }
    if let Some(p) = &a.parent {
        q.push(("parent", task_id(ctx, p)?));
    } else if a.top {
        q.push(("parent", "none".into()));
    }
    if let Some(text) = &a.query {
        q.push(("q", text.clone()));
    }
    if let Some(s) = &a.sort {
        q.push(("sort", s.clone()));
    }

    let labels = resolve::labels(ctx)?;
    let topics = resolve::topics(ctx)?;
    if let Some(name) = &a.topic {
        let p = resolve::pick_topic(&topics, name)?;
        q.push(("topic", p["id"].as_str().unwrap_or_default().to_owned()));
    }
    // Two labels can have the same name, so filter here.
    let label_ids = match &a.label {
        Some(name) => {
            let ids = resolve::label_ids(&labels, name);
            if ids.is_empty() {
                return Err(Fail::new(format!("no label {name:?}")));
            }
            Some(ids)
        }
        None => {
            if let Some(n) = a.limit {
                q.push(("limit", n.max(1).to_string()));
            }
            None
        }
    };

    let query: Vec<String> = q.iter().map(|(k, v)| format!("{k}={}", enc(v))).collect();
    let mut found = ctx.api.get(&format!("/api/v2/tasks?{}", query.join("&")))?;
    let mut tasks = found["tasks"].as_array().cloned().unwrap_or_default();
    if let Some(ids) = label_ids {
        tasks.retain(|i| {
            i["labels"]
                .as_array()
                .is_some_and(|ls| ls.iter().any(|l| ids.iter().any(|id| l == id.as_str())))
        });
        if let Some(n) = a.limit {
            tasks.truncate(n.max(1));
        }
        found = json!({ "tasks": tasks });
    }

    let names = Names::new(&labels, &topics);
    let today = dates::today();
    let st = ctx.style;
    ctx.out.show(&found, || {
        if tasks.is_empty() {
            return match (a.notes, a.with_notes()) {
                (true, _) => "No notes.",
                (_, true) => "No tasks or notes.",
                _ => "No tasks.",
            }
            .into();
        }
        let (mut notes, tasks): (Vec<Value>, Vec<Value>) =
            tasks.into_iter().partition(|i| i["status"].is_null());
        let rows: Vec<Vec<String>> = tasks
            .iter()
            .map(|i| view::row(st, i, &names, today))
            .collect();
        let mut groups = Vec::new();
        if !rows.is_empty() {
            groups.push(table(&rows));
        }
        if !notes.is_empty() {
            for n in &mut notes {
                let topic = n["topic_id"].as_str().and_then(|t| names.topics.get(t));
                n["topic"] = json!(topic);
            }
            groups.push(crate::notes::text(st, &notes));
        }
        groups.join("\n\n")
    });
    Ok(())
}

/// `slate show 7k3`: everything about one task, with its link.
pub fn show(ctx: &Ctx, key: &str) -> Done {
    let mut task = get(ctx, key)?;
    if let Some(id) = task["short_id"].as_str() {
        task["link"] = json!(format!("{}/t/{id}", ctx.api.url));
    }
    let labels = resolve::labels(ctx)?;
    let topics = resolve::topics(ctx)?;
    let parent = match task["parent_id"].as_str() {
        Some(p) => get(ctx, p).ok(),
        None => None,
    };
    let names = Names::new(&labels, &topics).with_spaces(&crate::spaces::all(ctx)?);
    let st = ctx.style;
    let today = dates::today();
    ctx.out.show(&task, || {
        view::detail(st, &task, parent.as_ref(), &names, today)
    });
    Ok(())
}

#[derive(Debug, Args)]
pub struct AddArgs {
    /// The quick-add line: title, 45m, fri, !priority, #label, @topic.
    text: Vec<String>,

    /// backlog, todo (default), in_progress, done or canceled.
    #[arg(long)]
    status: Option<String>,

    /// How long it should take: 45m, 2h, 1h30, 1.5h.
    #[arg(short, long, value_name = "LENGTH")]
    estimate: Option<String>,

    /// The day to do it: today, fri, next mon, dec 24.
    #[arg(long, value_name = "DAY")]
    on: Option<String>,

    /// The time to do it: 10:00, 9:30 or 3pm. Without --on it's today.
    #[arg(long, value_name = "TIME")]
    at: Option<String>,

    /// urgent, high, medium, low or none.
    #[arg(short, long)]
    priority: Option<String>,

    /// A label; repeat for more. Made if it doesn't exist.
    #[arg(short, long)]
    label: Vec<String>,

    /// A topic.
    #[arg(long, alias = "project")]
    topic: Option<String>,

    /// The deadline: today, fri, next mon, dec 24, 2026-12-24.
    #[arg(long, value_name = "DAY")]
    due: Option<String>,

    /// A space it's in (see slate spaces); repeat for more, the main one
    /// first. A task in a topic is in the topic's spaces already.
    #[arg(short, long, aliases = ["area", "interest"], short_aliases = ['a', 'i'])]
    space: Vec<String>,

    /// Make it a subtask of this task (7k3m).
    #[arg(long, value_name = "TASK")]
    parent: Option<String>,

    /// Description, in markdown.
    #[arg(short, long)]
    description: Option<String>,

    /// Save a note instead: something to keep, like a link or an idea. A
    /// note needs no estimate or day, and has no priority or subtasks.
    #[arg(long, conflicts_with_all = ["estimate", "on", "at", "priority", "due", "parent"])]
    note: bool,
}

/// The line to add: the arguments, else one line from stdin (asking for
/// it on a terminal).
fn line(text: &[String], what: &str) -> Result<String, Fail> {
    if !text.is_empty() {
        return Ok(text.join(" "));
    }
    use std::io::{BufRead, IsTerminal, Write};
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        eprint!("New {what}: ");
        let _ = std::io::stderr().flush();
    }
    let mut s = String::new();
    stdin
        .lock()
        .read_line(&mut s)
        .map_err(|e| format!("reading the {what}: {e}"))?;
    Ok(s.trim().to_owned())
}

pub fn add(ctx: &Ctx, a: AddArgs) -> Done {
    let what = if a.note { "note" } else { "task" };
    let text = line(&a.text, what)?;
    let parent = a.parent.as_deref().map(|p| get(ctx, p)).transpose()?;
    let labels = resolve::labels(ctx)?;
    let topics = resolve::topics(ctx)?;
    let today = dates::today();

    let spaces = crate::spaces::all(ctx)?;
    let mut parsed = quickadd::parse(
        &text,
        &quickadd::Known {
            labels: &labels,
            topics: &topics,
            spaces: &spaces,
            today,
            note: a.note,
        },
    );
    if parsed.title.trim().is_empty() {
        return Err(format!("the {what} needs a title").into());
    }
    if let Some(p) = &a.priority {
        parsed.priority =
            Some(view::priority(p).ok_or_else(|| Fail::new(format!("unknown priority {p:?}")))?);
    }
    if let Some(d) = &a.due {
        parsed.due = dates::flag(d, today)?;
    }
    if let Some(p) = &a.topic {
        parsed.topic = Some(
            resolve::pick_topic(&topics, p)?["id"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
        );
    }
    for name in &a.label {
        match resolve::label_ids(&labels, name).first() {
            Some(id) if !parsed.labels.contains(id) => parsed.labels.push(id.clone()),
            Some(_) => {}
            None => {
                let name = name.trim_start_matches('#').to_owned();
                if !parsed
                    .new_labels
                    .iter()
                    .any(|n| n.eq_ignore_ascii_case(&name))
                {
                    parsed.new_labels.push(name);
                }
            }
        }
    }
    let status = match &a.status {
        Some(s) => Some(view::status(s).ok_or_else(|| Fail::new(format!("unknown status {s:?}")))?),
        None => None,
    };
    if let Some(e) = &a.estimate {
        parsed.estimate = Some(crate::estimate::minutes(e)?);
    }
    if let Some(t) = &a.at {
        parsed.do_at = dates::at_flag(t)?;
    }
    if let Some(d) = &a.on {
        parsed.do_on = dates::flag(d, today)?;
    }
    if parsed.do_at.is_some() && parsed.do_on.is_none() {
        parsed.do_on = Some(today);
    }
    let in_spaces = match &parsed.space {
        Some(id) if a.space.is_empty() => vec![id.clone()],
        _ => crate::spaces::ids(ctx, &a.space)?,
    };
    // A subtask is part of its parent's plan, and closed work needs none.
    let open = !matches!(status, Some("done" | "canceled"));
    let mut note = a.note;
    if !note && parent.is_none() && open {
        match plan::complete(parsed.estimate, parsed.do_on, today, ctx.out.json)? {
            Some((e, d)) => (parsed.estimate, parsed.do_on) = (Some(e), Some(d)),
            None => note = true,
        }
    }

    let mut body = json!({
        "title": parsed.title,
        "priority": parsed.priority.unwrap_or(0),
        "labels": parsed.labels,
        "topic_id": parsed.topic,
        "due": parsed.due.map(|d| d.to_string()),
        "parent_id": parent.as_ref().map(|p| p["id"].clone()),
    });
    if !note {
        body["estimate"] = json!(parsed.estimate);
        body["do_on"] = json!(parsed.do_on.map(|d| d.to_string()));
        body["do_at"] = json!(parsed.do_at);
    }
    if let Some(d) = &a.description {
        body["description"] = json!(d);
    }
    if !in_spaces.is_empty() {
        body["spaces"] = json!(in_spaces);
    }
    // No status is what makes it a note.
    body["status"] = if note {
        Value::Null
    } else {
        json!(status.unwrap_or("todo"))
    };
    let task = if parsed.new_labels.is_empty() {
        ctx.api.post("/api/v2/tasks", &body)?
    } else {
        let body = body.as_object().cloned().unwrap_or_default();
        crate::save::with_new_labels(ctx, None, &body, &parsed.new_labels)?
    };

    let all_labels = resolve::labels(ctx)?;
    let names = Names::new(&all_labels, &topics);
    let st = ctx.style;
    ctx.out.show(&task, || {
        let row = view::row(st, &task, &names, today);
        let what = if note { "Added note" } else { "Added" };
        let mut out = format!("{what} {}", table(&[row]));
        let opened = task["reopened"].as_array().into_iter().flatten();
        for name in opened.filter_map(Value::as_str) {
            out.push_str(&format!("\nReopened {}", st.bold(name)));
        }
        out
    });
    Ok(())
}

/// `slate today`: open tasks set for today or earlier, or due by today.
pub fn today(ctx: &Ctx) -> Done {
    let today = dates::today();
    let mut tasks: Vec<Value> = Vec::new();
    for filter in ["do_on_before", "due_before"] {
        let q = [
            format!("status={}", enc(OPEN)),
            format!("{filter}={today}"),
            "sort=do_on".to_owned(),
        ];
        let found = ctx.api.get(&format!("/api/v2/tasks?{}", q.join("&")))?;
        for t in found["tasks"].as_array().into_iter().flatten() {
            if !tasks.iter().any(|x| x["id"] == t["id"]) {
                tasks.push(t.clone());
            }
        }
    }
    let planned: i64 = tasks.iter().filter_map(|t| t["estimate"].as_i64()).sum();
    let unestimated = tasks.iter().filter(|t| t["estimate"].is_null()).count();
    let labels = resolve::labels(ctx)?;
    let topics = resolve::topics(ctx)?;
    let names = Names::new(&labels, &topics);
    let st = ctx.style;
    let found = json!({ "tasks": tasks, "estimated_minutes": planned, "unestimated": unestimated });
    ctx.out.show(&found, || {
        if tasks.is_empty() {
            return "Nothing set for today.".into();
        }
        let rows: Vec<Vec<String>> = tasks
            .iter()
            .map(|i| view::row(st, i, &names, today))
            .collect();
        let mut out = table(&rows);
        let mut sum = format!("{} planned", crate::estimate::show(planned));
        if unestimated > 0 {
            sum.push_str(&format!(", {unestimated} without an estimate"));
        }
        out.push_str(&format!("\n{}", st.dim(&sum)));
        out
    });
    Ok(())
}
