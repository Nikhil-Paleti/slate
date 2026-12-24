//! Tasks that come back: bills every month, trash day every Tuesday. Each
//! turn is a task of its own with the same rule (`repeats`, see
//! `slate_core::repeat`), and stands for one date (`repeat_day`), wherever
//! its day was moved.

use jiff::civil::Date;
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;
use slate_core::dates::add;
use slate_core::repeat::Rule;

use crate::habits::parse_date;
use crate::rest::Fields;

/// The date after this turn: past the date it stands for and all of its
/// days, so moving its day doesn't move the rest.
pub fn next_day(
    rule: &Rule,
    repeat_day: Option<&str>,
    do_on: Option<&str>,
    do_until: Option<&str>,
) -> Option<Date> {
    let last = [repeat_day.or(do_on), do_on, do_until]
        .into_iter()
        .flatten()
        .filter_map(parse_date)
        .max()?;
    rule.next(last)
}

/// [`next_day`] of a task as the API shows it, for one that's still open.
pub fn next_of(task: &Value) -> Option<String> {
    if !matches!(
        task["status"].as_str(),
        Some("backlog" | "todo" | "in_progress")
    ) {
        return None;
    }
    let rule = Rule::from_json(&task["repeats"])?;
    let day = |f: &str| task[f].as_str();
    next_day(&rule, day("repeat_day"), day("do_on"), day("do_until")).map(|d| d.to_string())
}

/// A task given a rule starts on its own day when that's one of the rule's
/// dates, and else on the first after it, or after today for a day that has
/// passed. With no day it's from today. A rule taken away takes its dates
/// along, and the rule it has already changes nothing.
pub fn start(c: &Connection, id: &str, body: &mut Fields) -> anyhow::Result<()> {
    let Some(given) = body.get("repeats") else {
        return Ok(());
    };
    // A rule slate can't read is refused when it's set.
    let rule = Rule::from_json(given);
    let (now, stored): (Option<String>, Option<String>) = c
        .query_row(
            "SELECT repeats, do_on FROM tasks WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .unwrap_or_default();
    if rule.is_some() && rule == now.as_deref().and_then(read) && !body.contains_key("do_on") {
        body.remove("repeats");
        return Ok(());
    }
    let mut first = Value::Null;
    if let Some(rule) = rule {
        let today = crate::plan::today();
        let day = |v: Option<&Value>| v.and_then(Value::as_str).and_then(parse_date);
        let given = body.contains_key("do_on");
        let from = match given {
            true => day(body.get("do_on")),
            false => stored.as_deref().and_then(parse_date),
        };
        let first_on = match from {
            Some(d) if !given && rule.from(d) != Some(d) => rule.from(d.max(today)),
            from => rule.from(from.unwrap_or(today)),
        };
        if let Some(on) = first_on {
            // Several days sent with it move along.
            if let (Some(from), Some(until)) = (from, day(body.get("do_until"))) {
                let until = add(until, i64::from((on - from).get_days()));
                body.insert("do_until".into(), until.to_string().into());
            }
            first = Value::from(on.to_string());
            body.insert("do_on".into(), first.clone());
        }
    }
    body.insert("repeat_day".into(), first);
    body.insert("missed_on".into(), Value::Null);
    Ok(())
}

/// A rule as the database holds it.
fn read(text: &str) -> Option<Rule> {
    Rule::from_json(&serde_json::from_str(text).ok()?)
}

#[cfg(test)]
mod tests {
    use crate::testutil::TestApp;
    use axum::http::{Method, StatusCode};
    use serde_json::{Value, json};

    async fn patch(app: &TestApp, id: &str, body: Value) -> Value {
        let uri = format!("/api/v2/tasks/{id}");
        let (status, out) = app.request(Method::PATCH, &uri, Some(body)).await;
        assert_eq!(status, StatusCode::OK, "{out}");
        out
    }

    fn days(t: &Value) -> [&Value; 3] {
        [&t["do_on"], &t["repeat_day"], &t["next_on"]]
    }

    #[tokio::test]
    async fn a_repeat_starts_on_its_first_date() {
        let app = TestApp::new().await;
        let add = |body: Value| {
            let mut task = json!({"title": "Trash", "estimate": 10, "do_on": "2099-12-24"});
            task.as_object_mut()
                .unwrap()
                .extend(body.as_object().unwrap().clone());
            app.post("/api/v2/tasks", task)
        };
        // 2099-12-24 is a Thursday.
        let (status, t) = add(json!({"repeats": {"every": "week", "days": [5, 2]}})).await;
        assert_eq!(status, StatusCode::CREATED, "{t}");
        assert_eq!(t["repeats"], json!({"every": "week", "days": [2, 5]}));
        assert_eq!(days(&t), ["2099-12-25", "2099-12-25", "2099-12-29"]);
        let (_, t) = add(json!({"repeats": {"every": "month", "day": 24}})).await;
        assert_eq!(days(&t), ["2099-12-24", "2099-12-24", "2100-01-24"]);
        let (_, t) = add(json!({"repeats": {"every": "year", "month": 2, "day": 29}})).await;
        assert_eq!(days(&t), ["2100-02-28", "2100-02-28", "2101-02-28"]);
        let (_, t) =
            add(json!({"do_until": "2099-12-25", "repeats": {"every": "month", "day": 1}})).await;
        assert_eq!(
            (&t["do_on"], &t["do_until"]),
            (&json!("2100-01-01"), &json!("2100-01-02"))
        );
        let (status, _) = add(json!({"repeats": {"every": "month", "day": 32}})).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

        // One that takes several days keeps them, and the next is after the last.
        let (_, t) = add(json!({"do_until": "2099-12-26"})).await;
        let id = t["id"].as_str().unwrap();
        let rule = json!({"every": "week", "days": [1, 2]});
        let t = patch(&app, id, json!({"repeats": rule.clone()})).await;
        assert_eq!(days(&t), ["2099-12-28", "2099-12-28", "2100-01-04"]);
        assert_eq!(t["do_until"], "2099-12-30");
        // Moving its day leaves the rest where they were.
        let t = patch(&app, id, json!({"do_on": "2099-12-21"})).await;
        assert_eq!(days(&t), ["2099-12-21", "2099-12-28", "2099-12-29"]);
        // The rule it has already changes nothing.
        let t = patch(&app, id, json!({"repeats": rule})).await;
        assert_eq!(days(&t), ["2099-12-21", "2099-12-28", "2099-12-29"]);
        let t = patch(&app, id, json!({"status": "done"})).await;
        assert_eq!(t["next_on"], json!(null));
        let t = patch(&app, id, json!({"repeats": null})).await;
        assert_eq!(days(&t), [&json!("2099-12-21"), &json!(null), &json!(null)]);
    }

    #[tokio::test]
    async fn a_day_that_has_passed_starts_from_today() {
        let app = TestApp::new().await;
        let today = crate::plan::today().to_string();
        let old = json!({"id": "t", "title": "Trash", "estimate": 10, "do_on": "2020-01-01"});
        app.post("/api/v2/tasks", old).await;
        // It's one of the rule's dates, so it's late.
        let t = patch(&app, "t", json!({"repeats": {"every": "month", "day": 1}})).await;
        assert_eq!(days(&t)[0], "2020-01-01");
        let t = patch(
            &app,
            "t",
            json!({"repeats": {"every": "week", "days": [1]}}),
        )
        .await;
        assert!(t["do_on"].as_str().unwrap() >= today.as_str(), "{t}");
        // A note takes one too, and has no day of its own yet.
        let rule = json!({"every": "week", "days": [1, 2, 3, 4, 5, 6, 7]});
        let note = json!({"title": "Stretch", "status": null, "repeats": rule});
        let (status, t) = app.post("/api/v2/tasks", note).await;
        assert_eq!(status, StatusCode::CREATED, "{t}");
        assert_eq!(days(&t), [&json!(today), &json!(today), &json!(null)]);
    }
}
