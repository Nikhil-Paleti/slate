//! Issue commands: `slate ls` and friends.

use clap::Args;
use serde_json::{Value, json};

use crate::out::{Done, Fail, table};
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

    /// Include done and canceled issues.
    #[arg(short, long)]
    all: bool,

    /// urgent, high, medium, low or none.
    #[arg(short, long)]
    priority: Option<String>,

    /// Only issues with this label.
    #[arg(short, long)]
    label: Option<String>,

    /// Only issues in this project.
    #[arg(long)]
    project: Option<String>,

    /// Due on or before this day: today, fri, dec 24, 2026-12-24.
    #[arg(long, value_name = "DAY")]
    due: Option<String>,

    /// Sub-issues of this issue (WRK-12).
    #[arg(long, value_name = "ISSUE", conflicts_with = "top")]
    parent: Option<String>,

    /// Leave sub-issues out.
    #[arg(long)]
    top: bool,

    /// Words that must all be in the title.
    #[arg(short, long)]
    query: Option<String>,

    /// priority (default), due, updated, created or manual (board order).
    #[arg(long)]
    sort: Option<String>,

    /// At most this many.
    #[arg(short = 'n', long)]
    limit: Option<usize>,
}

/// The issue's id from its short id (WRK-12) or id.
pub fn issue_id(ctx: &Ctx, key: &str) -> Result<String, Fail> {
    let issue = get(ctx, key)?;
    Ok(issue["id"].as_str().unwrap_or_default().to_owned())
}

/// One issue, with its sub-issues under `children`.
pub fn get(ctx: &Ctx, key: &str) -> Result<Value, Fail> {
    ctx.api
        .get(&format!("/api/issues/{}", enc(key.trim())))
        .map_err(|e| match e {
            crate::api::Error::Api { status: 404, .. } => Fail {
                code: "not_found",
                message: format!("no issue {key}"),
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
    if let Some(p) = &a.parent {
        q.push(("parent", issue_id(ctx, p)?));
    } else if a.top {
        q.push(("parent", "none".into()));
    }
    if let Some(text) = &a.query {
        q.push(("q", text.clone()));
    }
    if let Some(s) = &a.sort {
        q.push(("sort", s.clone()));
    }

    let labels = resolve::labels(ctx, space_id.as_deref())?;
    let projects = resolve::projects(ctx, space_id.as_deref())?;
    if let Some(name) = &a.project {
        let p = resolve::pick_project(&projects, name)?;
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
    let mut found = ctx.api.get(&format!("/api/issues?{}", query.join("&")))?;
    let mut issues = found["issues"].as_array().cloned().unwrap_or_default();
    if let Some(ids) = label_ids {
        issues.retain(|i| {
            i["labels"]
                .as_array()
                .is_some_and(|ls| ls.iter().any(|l| ids.iter().any(|id| l == id.as_str())))
        });
        if let Some(n) = a.limit {
            issues.truncate(n.max(1));
        }
        found = json!({ "issues": issues });
    }

    let names = Names::new(&labels, &projects);
    let today = dates::today();
    let st = ctx.style;
    ctx.out.show(&found, || {
        if issues.is_empty() {
            return "No issues.".into();
        }
        let rows: Vec<Vec<String>> = issues
            .iter()
            .map(|i| view::row(st, i, &names, today))
            .collect();
        table(&rows)
    });
    Ok(())
}

/// `slate show WRK-12`: everything about one issue.
pub fn show(ctx: &Ctx, key: &str) -> Done {
    let issue = get(ctx, key)?;
    let space = issue["space_id"].as_str();
    let labels = resolve::labels(ctx, space)?;
    let projects = resolve::projects(ctx, space)?;
    let parent = match issue["parent_id"].as_str() {
        Some(p) => get(ctx, p).ok(),
        None => None,
    };
    let names = Names::new(&labels, &projects);
    let st = ctx.style;
    let today = dates::today();
    ctx.out.show(&issue, || {
        view::detail(st, &issue, parent.as_ref(), &names, today)
    });
    Ok(())
}
