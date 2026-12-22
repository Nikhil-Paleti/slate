//! Task commands: `slate ls` and friends.

use clap::Args;
use serde_json::{Value, json};

use crate::out::{Done, Fail, table};
use crate::quickadd;
use crate::resolve::{self, enc};
use crate::view::{self, Names};
use crate::{Ctx, dates};

/// Statuses `slate ls` shows unless told otherwise.
const OPEN: &str = "backlog,todo,in_progress";

#[derive(Debug, Args)]
pub struct LsArgs {
    /// Space key or name, or `all`. Default: the one from `slate use`, else all.
    #[arg(short, long)]
    space: Option<String>,

    /// Statuses, comma separated: todo,in_progress. Default: not done or canceled.
    #[arg(long, value_delimiter = ',', conflicts_with = "all")]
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
    #[arg(long, alias = "project", conflicts_with = "no_area")]
    topic: Option<String>,

    /// Only tasks in this area.
    #[arg(long, alias = "interest", conflicts_with = "no_area")]
    area: Option<String>,

    /// Only tasks with no topic and no area.
    #[arg(long, alias = "inbox")]
    no_area: bool,

    /// Due on or before this day: today, fri, dec 24, 2026-12-24.
    #[arg(long, value_name = "DAY")]
    due: Option<String>,

    /// Set to work on on or before this day: today, fri, dec 24.
    #[arg(long, value_name = "DAY")]
    on: Option<String>,

    /// Only tasks with no estimate.
    #[arg(long)]
    unestimated: bool,

    /// Subtasks of this task (WRK-12).
    #[arg(long, value_name = "TASK", conflicts_with = "top")]
    parent: Option<String>,

    /// Leave subtasks out.
    #[arg(long)]
    top: bool,

    /// Words that must all be in the title or description.
    #[arg(short, long)]
    query: Option<String>,

    /// Only archived tasks (archived themselves, or with their topic,
    /// parent or area).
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

    /// List notes (links, ideas, things to keep) instead of tasks.
    #[arg(long)]
    notes: bool,
}

/// The task's id from its short id (WRK-12) or id.
pub fn task_id(ctx: &Ctx, key: &str) -> Result<String, Fail> {
    let task = get(ctx, key)?;
    Ok(task["id"].as_str().unwrap_or_default().to_owned())
}

/// One task, with its subtasks under `children`.
pub fn get(ctx: &Ctx, key: &str) -> Result<Value, Fail> {
    ctx.api
        .get(&format!("/api/tasks/{}", enc(key.trim())))
        .map_err(|e| match e {
            crate::api::Error::Api { status: 404, .. } => Fail {
                code: "not_found",
                message: format!("no task {key}"),
                exit: crate::out::EXIT_FAILED,
            },
            e => e.into(),
        })
}

pub fn ls(ctx: &Ctx, a: LsArgs) -> Done {
    let space = resolve::space(ctx, a.space.as_deref())?;
    let space_id = space
        .as_ref()
        .and_then(|s| s["id"].as_str())
        .map(str::to_owned);
    let mut q: Vec<(&str, String)> = Vec::new();
    if let Some(id) = &space_id {
        q.push(("space", id.clone()));
    }
    if a.archived {
        q.push(("archived", "only".into()));
    } else if a.with_archived {
        q.push(("archived", "include".into()));
    }
    if !a.all {
        let status = if a.status.is_empty() {
            OPEN.to_owned()
        } else {
            a.status
                .iter()
                .map(|s| view::status(s).ok_or_else(|| Fail::new(format!("unknown status {s:?}"))))
                .collect::<Result<Vec<_>, _>>()?
                .join(",")
        };
        q.push(("status", status));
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
    if a.unestimated {
        q.push(("unestimated", "true".into()));
    }
    if let Some(name) = &a.area {
        let areas = crate::areas::all(ctx)?;
        let id = crate::areas::pick(&areas, name)?["id"].as_str();
        q.push(("interest", id.unwrap_or_default().to_owned()));
    }
    if a.no_area {
        q.push(("inbox", "true".into()));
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
    if a.notes {
        q.push(("kind", "note".into()));
    }

    let labels = resolve::labels(ctx, space_id.as_deref())?;
    let topics = resolve::topics(ctx, space_id.as_deref())?;
    if let Some(name) = &a.topic {
        let p = resolve::pick_topic(&topics, name)?;
        q.push(("project", p["id"].as_str().unwrap_or_default().to_owned()));
    }
    // A label name can be in more than one space, so filter here.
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
    let mut found = ctx.api.get(&format!("/api/tasks?{}", query.join("&")))?;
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
            return if a.notes { "No notes." } else { "No tasks." }.into();
        }
        let rows: Vec<Vec<String>> = tasks
            .iter()
            .map(|i| view::row(st, i, &names, today))
            .collect();
        table(&rows)
    });
    Ok(())
}

/// `slate show WRK-12`: everything about one task.
pub fn show(ctx: &Ctx, key: &str) -> Done {
    let task = get(ctx, key)?;
    let space = task["space_id"].as_str();
    let labels = resolve::labels(ctx, space)?;
    let topics = resolve::topics(ctx, space)?;
    let parent = match task["parent_id"].as_str() {
        Some(p) => get(ctx, p).ok(),
        None => None,
    };
    let names = Names::new(&labels, &topics).with_areas(&crate::areas::all(ctx)?);
    let st = ctx.style;
    let today = dates::today();
    ctx.out.show(&task, || {
        view::detail(st, &task, parent.as_ref(), &names, today)
    });
    Ok(())
}

#[derive(Debug, Args)]
pub struct AddArgs {
    /// The quick-add line: title plus !priority #label @topic and a due day.
    text: Vec<String>,

    /// Space key or name. Default: the parent's, else the one from `slate use`.
    #[arg(short, long)]
    space: Option<String>,

    /// backlog, todo, in_progress, done or canceled. Default: todo with an
    /// estimate, backlog without one.
    #[arg(long)]
    status: Option<String>,

    /// How long it should take: 45m, 2h, 1h30, 1.5h.
    #[arg(short, long, value_name = "LENGTH")]
    estimate: Option<String>,

    /// The day to work on it: today, fri, next mon, dec 24.
    #[arg(long, value_name = "DAY")]
    on: Option<String>,

    /// The time to work on it: 10:00, 9:30 or 3pm. Without --on it's today.
    #[arg(long, value_name = "TIME")]
    at: Option<String>,

    /// urgent, high, medium, low or none.
    #[arg(short, long)]
    priority: Option<String>,

    /// A label; repeat for more. Made if it doesn't exist.
    #[arg(short, long)]
    label: Vec<String>,

    /// A topic in the space.
    #[arg(long, alias = "project")]
    topic: Option<String>,

    /// Due day: today, fri, next mon, dec 24, 2026-12-24.
    #[arg(long, value_name = "DAY")]
    due: Option<String>,

    /// An area it's in (see slate areas); repeat for more, the main one
    /// first. A task in a topic is in the topic's areas already.
    #[arg(short, long, alias = "interest", short_alias = 'i')]
    area: Vec<String>,

    /// Make it a subtask of this task (WRK-12).
    #[arg(long, value_name = "TASK")]
    parent: Option<String>,

    /// Description, in markdown.
    #[arg(short, long)]
    description: Option<String>,

    /// Add a note instead: something to keep on a topic or an area,
    /// like a link or an idea. A note has no priority, due day, estimate,
    /// timer or subtasks, and stays out of task lists.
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
    let space = match (&a.space, &parent) {
        (None, Some(p)) => json!({"id": p["space_id"]}),
        _ => resolve::need_space(ctx, a.space.as_deref())?,
    };
    let space_id = space["id"].as_str().unwrap_or_default().to_owned();
    let labels = resolve::labels(ctx, Some(&space_id))?;
    let topics = resolve::topics(ctx, Some(&space_id))?;
    let today = dates::today();

    let mut parsed = quickadd::parse(&text, &labels, &topics, today);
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
    let estimate = match &a.estimate {
        Some(e) => Some(crate::estimate::minutes(
            e,
            crate::estimate::day_of(ctx, &space_id, e)?,
        )?),
        None => None,
    };
    let mut do_on = match &a.on {
        Some(d) => dates::flag(d, today)?,
        None => None,
    };
    let do_at = match &a.at {
        Some(t) => dates::at_flag(t)?,
        None => None,
    };
    if do_at.is_some() && do_on.is_none() {
        do_on = Some(today);
    }

    let mut body = json!({
        "space_id": space_id,
        "title": parsed.title,
        "priority": parsed.priority.unwrap_or(0),
        "labels": parsed.labels,
        "project_id": parsed.topic,
        "due": parsed.due.map(|d| d.to_string()),
        "parent_id": parent.as_ref().map(|p| p["id"].clone()),
    });
    if let Some(s) = status {
        body["status"] = json!(s);
    }
    if let Some(m) = estimate {
        body["estimate"] = json!(m);
    }
    if let Some(d) = do_on {
        body["do_on"] = json!(d.to_string());
    }
    if let Some(t) = do_at {
        body["do_at"] = json!(t);
    }
    if let Some(d) = &a.description {
        body["description"] = json!(d);
    }
    if !a.area.is_empty() {
        body["areas"] = json!(crate::areas::ids(ctx, &a.area)?);
    }
    if a.note {
        body["kind"] = json!("note");
        if parsed.priority.is_some() || parsed.due.is_some() {
            return Err("a note takes no priority or due day".into());
        }
    }
    let task = if parsed.new_labels.is_empty() {
        ctx.api.post("/api/tasks", &body)?
    } else {
        let body = body.as_object().cloned().unwrap_or_default();
        crate::save::with_new_labels(ctx, None, &body, &space_id, &parsed.new_labels)?
    };

    let all_labels = resolve::labels(ctx, Some(&space_id))?;
    let names = Names::new(&all_labels, &topics);
    let st = ctx.style;
    ctx.out.show(&task, || {
        let row = view::row(st, &task, &names, today);
        let mut out = format!("Added {}", table(&[row]));
        let opened = task["reopened"].as_array().into_iter().flatten();
        for name in opened.filter_map(Value::as_str) {
            out.push_str(&format!("\nReopened {}", st.bold(name)));
        }
        out
    });
    Ok(())
}

#[derive(Debug, Args)]
pub struct TodayArgs {
    /// Space key or name, or `all`. Default: the one from `slate use`, else all.
    #[arg(short, long)]
    space: Option<String>,
}

/// `slate today`: open tasks set for today or earlier, or due by today.
pub fn today(ctx: &Ctx, a: TodayArgs) -> Done {
    let space = resolve::space(ctx, a.space.as_deref())?;
    let space_id = space
        .as_ref()
        .and_then(|s| s["id"].as_str())
        .map(str::to_owned);
    let today = dates::today();
    let mut tasks: Vec<Value> = Vec::new();
    for filter in ["do_on_before", "due_before"] {
        let mut q = vec![
            format!("status={}", enc(OPEN)),
            format!("{filter}={today}"),
            "sort=do_on".to_owned(),
        ];
        if let Some(id) = &space_id {
            q.push(format!("space={}", enc(id)));
        }
        let found = ctx.api.get(&format!("/api/tasks?{}", q.join("&")))?;
        for t in found["tasks"].as_array().into_iter().flatten() {
            if !tasks.iter().any(|x| x["id"] == t["id"]) {
                tasks.push(t.clone());
            }
        }
    }
    let planned: i64 = tasks.iter().filter_map(|t| t["estimate"].as_i64()).sum();
    let unestimated = tasks.iter().filter(|t| t["estimate"].is_null()).count();
    let labels = resolve::labels(ctx, space_id.as_deref())?;
    let topics = resolve::topics(ctx, space_id.as_deref())?;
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
