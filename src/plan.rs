//! A task's plan: how long it should take (`estimate`) and the day he means
//! to do it (`do_on`). A new task gets both, and so does a note that becomes
//! one. A subtask needs neither: it's part of its parent's plan.
//!
//! Only the API and the tools ask for it, never sync, so nothing made on a
//! device is lost. A task without a plan, from before this or from such a
//! device, keeps its status and can be edited; it's asked for both when it
//! moves to Todo or In progress.

use rusqlite::{Connection, OptionalExtension};

use crate::model::Reject;

/// What a task's plan was before a write.
pub struct Plan {
    name: Option<String>,
    /// None for a note.
    status: Option<String>,
    estimate: bool,
    day: bool,
    subtask: bool,
}

/// SQL that is true for open work with no estimate or no day: `t` is a
/// `tasks` alias.
pub fn missing_sql(t: &str) -> String {
    format!(
        "({t}.status IN ('backlog', 'todo', 'in_progress') AND {t}.parent_id IS NULL
          AND ({t}.estimate IS NULL OR {t}.do_on IS NULL))"
    )
}

/// [`missing_sql`] for a task as the API reads it.
pub fn is_missing(task: &serde_json::Value) -> bool {
    matches!(
        task["status"].as_str(),
        Some("backlog" | "todo" | "in_progress")
    ) && task["parent_id"].is_null()
        && (task["estimate"].is_null() || task["do_on"].is_null())
}

impl Plan {
    pub fn of(c: &Connection, id: &str) -> rusqlite::Result<Option<Self>> {
        c.prepare_cached(
            "SELECT short_id, status, estimate IS NOT NULL, do_on IS NOT NULL,
                    parent_id IS NOT NULL
             FROM tasks WHERE id = ?1",
        )?
        .query_row([id], |r| {
            Ok(Plan {
                name: r.get(0)?,
                status: r.get(1)?,
                estimate: r.get(2)?,
                day: r.get(3)?,
                subtask: r.get(4)?,
            })
        })
        .optional()
    }

    fn open(&self) -> bool {
        matches!(
            self.status.as_deref(),
            Some("backlog" | "todo" | "in_progress")
        )
    }

    fn whole(&self) -> bool {
        self.estimate && self.day
    }
}

/// Refuses a write that leaves the task `id` without the plan it needs.
/// `before` is its plan before the write, or None for a new task.
pub fn check(c: &Connection, id: &str, before: Option<&Plan>) -> anyhow::Result<()> {
    let Some(now) = Plan::of(c, id)? else {
        return Ok(());
    };
    if !now.open() || now.subtask || now.whole() {
        return Ok(());
    }
    let status = now.status.as_deref().unwrap_or_default();
    let asked = match before {
        None => true,
        Some(was) => {
            was.status.is_none()
                || (was.open() && was.whole())
                || (was.status != now.status && status != "backlog")
        }
    };
    if !asked {
        return Ok(());
    }
    let missing = match (now.estimate, now.day) {
        (false, false) => {
            "an estimate and a day: send estimate (minutes) and do_on (YYYY-MM-DD, the day to do it)"
        }
        (false, true) => "an estimate: send estimate (minutes)",
        _ => "a day: send do_on (YYYY-MM-DD, the day to do it)",
    };
    let who = match (before, &now.name) {
        (Some(_), Some(name)) => name.as_str(),
        _ => "a new task",
    };
    Err(Reject::new(
        "needs_plan",
        format!("{who} needs {missing}, or make it a note with status null"),
    )
    .into())
}

#[cfg(test)]
mod tests {
    use crate::testutil::TestApp;
    use axum::http::{Method, StatusCode};
    use serde_json::{Value, json};

    async fn send(app: &TestApp, id: Option<&str>, body: Value) -> (StatusCode, Value) {
        match id {
            None => app.request(Method::POST, "/api/v2/tasks", Some(body)).await,
            Some(id) => {
                let uri = format!("/api/v2/tasks/{id}");
                app.request(Method::PATCH, &uri, Some(body)).await
            }
        }
    }

    #[tokio::test]
    async fn a_new_task_needs_an_estimate_and_a_day() {
        let app = TestApp::new().await;
        for (body, want) in [
            (
                json!({"title": "x", "estimate": null}),
                "an estimate and a day",
            ),
            (json!({"title": "x", "estimate": 30}), "a day"),
            (json!({"title": "x", "do_on": "2026-12-24"}), "an estimate"),
            (
                json!({"title": "x", "status": "backlog", "do_on": null}),
                "an estimate and a day",
            ),
        ] {
            let (status, out) = send(&app, None, body.clone()).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
            assert_eq!(out["error"]["code"], "needs_plan");
            let message = out["error"]["message"].as_str().unwrap();
            assert!(message.contains(want), "{message}");
        }
        let plan = json!({"id": "a", "title": "x", "estimate": 30, "do_on": "2026-12-24"});
        let (_, out) = send(&app, None, plan).await;
        assert_eq!(out["status"], "todo");
        // What needs none: a subtask, a note, and work that's over.
        for body in [
            json!({"title": "x", "parent_id": "a", "status": "todo"}),
            json!({"title": "x", "status": null}),
            json!({"title": "x", "status": "done"}),
        ] {
            let (status, out) = send(&app, None, body.clone()).await;
            assert_eq!(status, StatusCode::CREATED, "{body}: {out}");
        }
    }

    #[tokio::test]
    async fn a_task_from_before_is_asked_when_it_moves_on() {
        let app = TestApp::new().await;
        let old = |id: &str, status: Option<&str>, estimate: Value| {
            let hlc = crate::testutil::hlc_at;
            let set = |f: &str, v: Value| json!({"entity": "task", "id": id, "field": f, "value": v, "hlc": hlc(1, "mac")});
            vec![
                set("title", json!(id)),
                set("status", json!(status)),
                set("estimate", estimate),
            ]
        };
        let changes: Vec<Value> = [
            old("a", Some("todo"), Value::Null),
            old("n", None, Value::Null),
            old("b", Some("backlog"), json!(30)),
        ]
        .concat();
        let push = json!({"client_id": "mac", "changes": changes});
        let (_, out) = app.post("/api/v2/sync/push", push).await;
        assert_eq!(out["results"][0]["result"], "accepted", "sync never asks");

        let ok = async |id: &str, body: Value| {
            let (status, out) = send(&app, Some(id), body.clone()).await;
            if status != StatusCode::OK {
                assert_eq!(out["error"]["code"], "needs_plan", "{body}: {out}");
            }
            status == StatusCode::OK
        };
        // Edited freely, with the status it has.
        assert!(ok("a", json!({"title": "Tune"})).await);
        assert!(ok("a", json!({"status": "todo"})).await);
        assert!(ok("a", json!({"status": "backlog"})).await);
        assert!(!ok("a", json!({"status": "in_progress"})).await);
        assert!(!ok("a", json!({"status": "in_progress", "estimate": 20})).await);
        let plan = json!({"status": "in_progress", "estimate": 20, "do_on": "2026-12-24"});
        assert!(ok("a", plan).await);
        // What has both can't lose one while it's open.
        assert!(!ok("a", json!({"do_on": null})).await);
        assert!(!ok("a", json!({"estimate": null, "status": "backlog"})).await);
        assert!(ok("a", json!({"do_on": "2026-12-25"})).await);
        assert!(ok("a", json!({"status": "done", "do_on": null})).await);
        // A note that becomes a task needs both, even in Backlog.
        assert!(!ok("n", json!({"status": "backlog"})).await);
        assert!(
            ok(
                "n",
                json!({"status": "backlog", "estimate": 5, "do_on": "2026-12-24"})
            )
            .await
        );
        assert!(ok("n", json!({"status": null})).await);

        let ids = async |q: &str| -> Vec<String> {
            let (_, out) = app.get(&format!("/api/v2/tasks?{q}")).await;
            let ids = |t: &Value| t["id"].as_str().unwrap().to_owned();
            out["tasks"].as_array().unwrap().iter().map(ids).collect()
        };
        assert_eq!(ids("needs_plan=true").await, ["b"]);
        assert_eq!(ids("needs_plan=false&status=done").await, ["a"]);
    }
}
