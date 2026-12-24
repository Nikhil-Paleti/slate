//! `today`: what a day holds, as the app's Today screen lists it
//! (web/src/lib/today.ts). Each task shows once, in the first list that
//! holds it.

use std::collections::{HashMap, HashSet};

use jiff::ToSpan;
use jiff::civil::Date;
use serde_json::{Value, json};
use slate_core::dates::share;

use super::names::Names;
use super::read::{Filter, parent_key};
use super::tools::{Ctx, ToolError, ToolResult};
use crate::habits::{parse_date, server_zone};
use crate::rest::tasks::MAX_LIST;

/// How many urgent or high tasks `up_next` holds.
const UP_NEXT: usize = 5;

pub fn today_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "day": { "type": "string", "description": "YYYY-MM-DD, today or tomorrow. Default today." }
        },
        "additionalProperties": false
    })
}

/// Today on the owner's calendar, as the app's Today screen has it.
fn calendar_today() -> Date {
    server_zone().to_datetime(jiff::Timestamp::now()).date()
}

/// The day an argument names, as YYYY-MM-DD.
pub fn day(given: &str, field: &str) -> Result<Date, ToolError> {
    let today = calendar_today();
    let day = match given.trim() {
        "today" => Some(today),
        "tomorrow" => today.checked_add(1.day()).ok(),
        d => parse_date(d),
    };
    day.ok_or_else(|| ToolError(format!("{field} is YYYY-MM-DD, today or tomorrow")))
}

/// Takes the tasks that pass out of `open`, in order.
fn take(open: &mut Vec<Value>, test: impl Fn(&Value) -> bool) -> Vec<Value> {
    let (taken, rest) = std::mem::take(open).into_iter().partition(test);
    *open = rest;
    taken
}

/// The last day a task is planned for: its only one, for most.
fn last_day(t: &Value) -> Option<&str> {
    t["do_until"].as_str().or(t["do_on"].as_str())
}

/// By time, what has no time last. What ties keeps its order.
fn timed(mut tasks: Vec<Value>) -> Vec<Value> {
    tasks.sort_by_key(|t| {
        let at = t["do_at"].as_str().unwrap_or_default().to_owned();
        (at.is_empty(), at)
    });
    tasks
}

/// What tasks add up to in a day, in minutes: one that takes several days
/// counts an even share. A subtask's time is part of its parent's, when
/// that's here too.
fn minutes<'a>(tasks: impl Iterator<Item = &'a Value> + Clone) -> i64 {
    let here: HashSet<&str> = tasks.clone().filter_map(|t| t["id"].as_str()).collect();
    tasks
        .filter(|t| t["parent_id"].as_str().is_none_or(|p| !here.contains(p)))
        .filter_map(|t| {
            let days = (t["do_on"].as_str(), t["do_until"].as_str());
            Some(share(t["estimate"].as_i64()?, days.0, days.1))
        })
        .sum()
}

/// `today`.
pub async fn today(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let now = calendar_today();
    let on = match &args["day"] {
        Value::Null => now,
        Value::String(s) => day(s, "day")?,
        _ => return Err(ToolError("day must be text".into())),
    };
    ctx.engine
        .db
        .call(move |c| {
            let names = Names::load(c)?;
            let mut open = match Filter::parse(&json!({})).and_then(|mut f| f.run(c, &names, MAX_LIST)) {
                Ok(rows) => rows,
                Err(e) => return Ok(Err(e)),
            };
            let unplanned = open.iter().filter(|t| crate::plan::is_missing(t)).count();
            let day = on.to_string();
            let day = day.as_str();
            // Planned after it's due, or never.
            let unplanned_by = |t: &Value| t["do_on"].as_str().is_none_or(|d| d > day);
            let is_late = |t: &Value| last_day(t).is_some_and(|d| d < day);
            let is_today = on == now;
            let late = match is_today {
                true => {
                    let mut late = timed(take(&mut open, is_late));
                    // The longest late first.
                    late.sort_by_key(|t| last_day(t).map(str::to_owned));
                    late
                }
                false => Vec::new(),
            };
            let planned = take(&mut open, |t| !unplanned_by(t) && !is_late(t));
            let planned = timed(planned);
            let due = take(&mut open, |t| {
                t["due"]
                    .as_str()
                    .is_some_and(|d| if is_today { d <= day } else { d == day })
                    && unplanned_by(t)
            });
            let mut lists = vec![("planned", planned), ("due", due)];
            if is_today {
                lists.insert(0, ("late", late));
                lists.push(("in_progress", take(&mut open, |t| t["status"] == "in_progress")));
                let mut next = take(&mut open, |t| matches!(t["priority"].as_i64(), Some(1 | 2)));
                next.truncate(UP_NEXT);
                lists.push(("up_next", next));
            }
            let mut out = json!({
                "date": day,
                "minutes_planned": minutes(
                    lists.iter().filter(|(k, _)| matches!(*k, "late" | "planned")).flat_map(|(_, l)| l)
                ),
            });
            if is_today {
                out["needs_plan"] = json!(unplanned);
            }
            let mut parents = HashMap::new();
            for (key, tasks) in &lists {
                let mut shown = Vec::with_capacity(tasks.len());
                for t in tasks {
                    let parent = parent_key(c, &mut parents, &t["parent_id"])?;
                    let mut task = names.task(t, parent.as_deref(), false);
                    super::links::show_blockers(c, t, &mut task)?;
                    shown.push(task);
                }
                out[*key] = json!(shown);
            }
            Ok(Ok(out))
        })
        .await?
}

#[cfg(test)]
mod tests {
    use super::calendar_today;
    use crate::mcp::test::{items, seed, tool, tool_error};
    use crate::testutil::TestApp;
    use jiff::ToSpan;
    use serde_json::{Value, json};

    fn titles(out: &Value, list: &str) -> Vec<String> {
        items(out, list)
            .iter()
            .map(|t| t["title"].as_str().unwrap().to_owned())
            .collect()
    }

    #[tokio::test]
    async fn a_day_holds_what_is_late_planned_and_due() {
        let app = TestApp::new().await;
        seed(&app).await;
        let on = |n: i64| calendar_today().checked_add(n.days()).unwrap().to_string();
        for (title, more) in [
            ("Any time", json!({"do_on": on(0), "estimate": 30})),
            (
                "At three",
                json!({"do_on": on(0), "do_at": "15:00", "estimate": 60}),
            ),
            ("Slipped", json!({"do_on": on(-2), "estimate": 15})),
            ("Tomorrow", json!({"do_on": on(1), "estimate": 45})),
            (
                "Due but later",
                json!({"do_on": on(3), "due": on(0), "estimate": 5}),
            ),
            (
                "Under way",
                json!({"do_on": on(4), "status": "in_progress", "estimate": 5}),
            ),
        ] {
            let mut args = more;
            args["title"] = json!(title);
            tool(&app, "create_task", args).await;
        }
        let parent = tool(&app, "list_tasks", json!({"query": "three"})).await;
        let parent = tool(&app, "get_task", json!({"id": parent["tasks"][0]["id"]})).await;
        let part = json!({"title": "Part of three", "parent_id": parent["uid"],
                          "do_on": on(0), "estimate": 20});
        app.post("/api/v2/tasks", part).await;
        tool(
            &app,
            "create_task",
            json!({"title": "A note", "kind": "note", "do_on": on(0)}),
        )
        .await;

        let out = tool(&app, "today", json!({})).await;
        assert_eq!(out["date"], on(0));
        assert_eq!(titles(&out, "late"), ["Slipped"]);
        assert_eq!(
            titles(&out, "planned"),
            ["At three", "Any time", "Part of three"]
        );
        // Groceries was due long ago and never planned.
        assert_eq!(titles(&out, "due"), ["Buy groceries", "Due but later"]);
        assert_eq!(titles(&out, "in_progress"), ["Under way"]);
        assert_eq!(titles(&out, "up_next"), ["Fix login bug"]);
        assert_eq!(
            out["minutes_planned"], 105,
            "a subtask is part of its parent"
        );

        assert_eq!(out["needs_plan"], 2, "the two from before plans");

        let out = tool(&app, "today", json!({"day": "tomorrow"})).await;
        assert_eq!(titles(&out, "planned"), ["Tomorrow"]);
        assert_eq!(
            (&out["date"], &out["minutes_planned"]),
            (&json!(on(1)), &json!(45))
        );
        assert!(out.get("late").is_none(), "{out}");
        // One that takes three days is on each of them, for a third of it,
        // and late only after the last.
        for (title, from, to) in [
            ("Paint the shed", -1, 1),
            ("Dig the beds", -4, -3),
            ("Fell the tree", 1, 2),
        ] {
            let days =
                json!({"title": title, "estimate": "3h", "do_on": on(from), "do_until": on(to)});
            let made = tool(&app, "create_task", days).await;
            assert_eq!(made["do_until"], on(to));
        }
        let out = tool(&app, "today", json!({})).await;
        assert_eq!(titles(&out, "late"), ["Dig the beds", "Slipped"]);
        assert!(titles(&out, "planned").contains(&"Paint the shed".into()));
        assert_eq!(titles(&out, "planned")[0], "At three", "times first");
        assert_eq!(out["minutes_planned"], 105 + 60 + 90);
        let out = tool(&app, "today", json!({"day": "tomorrow"})).await;
        assert_eq!(out["minutes_planned"], 45 + 60 + 90);
        let of = async |day: i64| {
            let found = tool(&app, "list_tasks", json!({"day": on(day)})).await;
            titles(&found, "tasks")
        };
        assert!(of(0).await.contains(&"Paint the shed".into()));
        assert_eq!(of(2).await, ["Fell the tree"]);

        let msg = tool_error(&app, "today", json!({"day": "friday"})).await;
        assert!(msg.contains("YYYY-MM-DD, today or tomorrow"), "{msg}");
    }
}
