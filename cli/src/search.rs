//! `slate search`: words in titles, descriptions, checklists and time
//! notes, across tasks, notes and topics, archived ones too.

use clap::Args;
use serde_json::Value;

use crate::out::{Done, Fail, table};
use crate::resolve::{self, enc};
use crate::{Ctx, dates, view};

#[derive(Debug, Args)]
pub struct SearchArgs {
    /// Words that must all match; the start of a word counts, and "quoted
    /// words" match as a phrase.
    #[arg(required = true, num_args = 1..)]
    words: Vec<String>,

    /// Space key or name. Default: every space.
    #[arg(short, long)]
    space: Option<String>,

    /// Only in this topic.
    #[arg(long, alias = "project")]
    topic: Option<String>,

    /// Only work in this area.
    #[arg(short, long, alias = "interest", short_alias = 'i')]
    area: Option<String>,

    /// task, note or topic. Default: all three.
    #[arg(short, long)]
    kind: Option<String>,

    /// Statuses, comma separated: done,canceled.
    #[arg(long, value_delimiter = ',')]
    status: Vec<String>,

    /// Closed (or made, if open) on or after this day: 2026-01-01, dec 3.
    #[arg(long, value_name = "DAY")]
    from: Option<String>,

    /// Closed (or made, if open) on or before this day.
    #[arg(long, value_name = "DAY")]
    to: Option<String>,

    /// Only archived work.
    #[arg(long, conflicts_with = "live")]
    archived: bool,

    /// Leave archived work out.
    #[arg(long)]
    live: bool,

    /// At most this many (default 50).
    #[arg(short = 'n', long)]
    limit: Option<usize>,
}

fn day(text: &str) -> Result<String, Fail> {
    Ok(dates::past(text, dates::habit_today())
        .map_err(Fail::new)?
        .to_string())
}

pub fn search(ctx: &Ctx, a: SearchArgs) -> Done {
    let mut q: Vec<(&str, String)> = vec![("q", a.words.join(" "))];
    let space = resolve::space(ctx, a.space.as_deref().or(Some("all")))?;
    let space_id = space
        .as_ref()
        .and_then(|s| s["id"].as_str())
        .map(str::to_owned);
    if let Some(id) = &space_id {
        q.push(("space", id.clone()));
    }
    if let Some(name) = &a.topic {
        let topics = resolve::topics(ctx, space_id.as_deref())?;
        let p = resolve::pick_topic(&topics, name)?;
        q.push(("project", p["id"].as_str().unwrap_or_default().to_owned()));
    }
    if let Some(name) = &a.area {
        let areas = crate::areas::all(ctx)?;
        let i = crate::areas::pick(&areas, name)?;
        q.push(("interest", i["id"].as_str().unwrap_or_default().to_owned()));
    }
    if let Some(k) = &a.kind {
        let k = k.trim().to_ascii_lowercase();
        // The API calls a topic a project.
        let k = if k == "topic" { "project".into() } else { k };
        q.push(("kind", k));
    }
    if !a.status.is_empty() {
        let statuses = a
            .status
            .iter()
            .map(|s| {
                view::status(s)
                    .map(str::to_owned)
                    .or_else(|| {
                        let s = s.trim().to_ascii_lowercase();
                        ["planned", "active", "paused"]
                            .contains(&s.as_str())
                            .then_some(s)
                    })
                    .ok_or_else(|| Fail::new(format!("unknown status {s:?}")))
            })
            .collect::<Result<Vec<_>, _>>()?;
        q.push(("status", statuses.join(",")));
    }
    if let Some(d) = &a.from {
        q.push(("from", day(d)?));
    }
    if let Some(d) = &a.to {
        q.push(("to", day(d)?));
    }
    if a.archived {
        q.push(("archived", "only".into()));
    } else if a.live {
        q.push(("archived", "exclude".into()));
    }
    if let Some(n) = a.limit {
        q.push(("limit", n.max(1).to_string()));
    }
    let query: Vec<String> = q.iter().map(|(k, v)| format!("{k}={}", enc(v))).collect();
    let found = ctx.api.get(&format!("/api/search?{}", query.join("&")))?;
    let results = found["results"].as_array().cloned().unwrap_or_default();
    let st = ctx.style;
    ctx.out.show(&found, || {
        if results.is_empty() {
            return "Nothing found.".into();
        }
        let rows: Vec<Vec<String>> = results.iter().map(|r| row(st, r)).collect();
        table(&rows)
    });
    Ok(())
}

/// One result: what it is, its title, where it matched and a snippet.
fn row(st: crate::out::Style, r: &Value) -> Vec<String> {
    let kind = r["kind"].as_str().unwrap_or("task");
    let item = if kind == "project" {
        &r["project"]
    } else {
        &r["task"]
    };
    let id = match kind {
        "project" => "topic".to_owned(),
        _ => item["identifier"].as_str().unwrap_or("").to_owned(),
    };
    let mut title = item[if kind == "project" { "name" } else { "title" }]
        .as_str()
        .unwrap_or("")
        .to_owned();
    if kind == "note" {
        title = format!("{title} {}", st.dim("note"));
    }
    if item["archived"].as_bool() == Some(true) {
        title = format!("{title} {}", st.dim("archived"));
    }
    let matched: Vec<&str> = r["matched"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let mut snippet = r["snippet"].as_str().unwrap_or("").replace('\n', " ");
    if matched.iter().all(|m| *m == "title" || *m == "name") {
        snippet.clear();
    }
    let snippet = snippet.replace("**", "");
    vec![
        st.dim(&id),
        title,
        st.dim(&matched.join(",")),
        st.dim(&snippet),
    ]
}
