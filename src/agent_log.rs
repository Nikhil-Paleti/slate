//! What agents changed on tasks and notes, for a task's history.
//!
//! The change engine calls [`record`] for each change to a task it accepts.
//! An agent's change adds a row to `agent_changes`; a later write to the
//! same field settles that row but never removes it. Only a purge does.

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde_json::{Value, json};

use crate::engine::Author;
use crate::hlc::Hlc;

/// The field of the row that says an agent made the task.
pub const MADE: &str = "made";

/// Fields an agent sets this soon after making a task are part of making it.
const MAKING_MS: i64 = 1000;

/// One accepted change to a task, with values as JSON text.
pub struct Edit<'a> {
    pub task: &'a str,
    pub field: &'a str,
    /// The value before, or `None` if the field was never set.
    pub old: Option<String>,
    pub value: String,
    /// The task's first change: it didn't exist before.
    pub first: bool,
}

/// What a field holds on a task that never set it.
pub(crate) fn unset(field: &str) -> Value {
    match field {
        "title" | "description" | "position" | "notes_position" => json!(""),
        "priority" => json!(0),
        "labels" => json!([]),
        "deleted" => json!(false),
        _ => Value::Null,
    }
}

/// Keeps an agent's change, or settles the one this change wrote over.
pub fn record(
    tx: &Transaction<'_>,
    edit: Edit<'_>,
    stamp: &Hlc,
    author: &Author,
) -> rusqlite::Result<()> {
    // Which turn of a repeat it is follows from the rest.
    if matches!(edit.field, "repeat_day" | "missed_on") {
        return Ok(());
    }
    let Edit {
        task, field, value, ..
    } = edit;
    let (hlc, at) = (stamp.to_string(), stamp.ms as i64);
    let add = |field: &str, old: Option<&str>, value: Option<&str>, agent: &str| {
        tx.prepare_cached(
            "INSERT INTO agent_changes (task_id, field, old, value, agent, hlc, at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )?
        .execute(params![task, field, old, value, agent, hlc, at])
        .map(|_| ())
    };
    if let (true, Some(agent)) = (edit.first, &author.agent) {
        return add(MADE, None, None, agent);
    }
    let old = edit.old.unwrap_or_else(|| unset(field).to_string());
    let standing: Option<(i64, Option<String>, String)> = tx
        .prepare_cached(
            "SELECT id, old, agent FROM agent_changes
             WHERE task_id = ?1 AND field = ?2 AND settled IS NULL
             ORDER BY id DESC LIMIT 1",
        )?
        .query_row([task, field], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()?;
    if old == value {
        // The same value again changes nothing: what stands still does, at the newer clock.
        if let Some((id, _, _)) = standing {
            tx.execute(
                "UPDATE agent_changes SET hlc = ?1 WHERE id = ?2",
                params![hlc, id],
            )?;
        }
        return Ok(());
    }
    let settle = |id: i64, how: &str| {
        tx.execute(
            "UPDATE agent_changes SET settled = ?1 WHERE id = ?2",
            params![how, id],
        )
        .map(|_| ())
    };
    // The value from before is an undo, whoever puts it back.
    if let Some((id, before, _)) = &standing
        && before.as_deref() == Some(value.as_str())
    {
        return settle(*id, "undone");
    }
    let Some(agent) = &author.agent else {
        return match standing {
            Some((id, _, _)) => settle(id, "changed"),
            None => Ok(()),
        };
    };
    let making: bool = tx
        .prepare_cached(
            "SELECT EXISTS (SELECT 1 FROM agent_changes
                WHERE task_id = ?1 AND field = ?2 AND agent = ?3 AND abs(at - ?4) <= ?5)",
        )?
        .query_row(params![task, MADE, agent, at, MAKING_MS], |r| r.get(0))?;
    match standing {
        _ if making => Ok(()),
        // An agent at the same field again is one change, from the value before the first.
        Some((id, _, by)) if by == *agent => tx
            .execute(
                "UPDATE agent_changes SET value = ?1, hlc = ?2, at = ?3 WHERE id = ?4",
                params![value, hlc, at, id],
            )
            .map(|_| ()),
        // Another agent's change stays in the history; undoing this one goes back past both.
        Some((id, before, _)) => {
            settle(id, "changed")?;
            add(field, before.as_deref(), Some(&value), agent)
        }
        None => add(field, Some(&old), Some(&value), agent),
    }
}

/// A task's agent changes, newest first, and since when they're kept.
pub fn read(c: &Connection, task: &str) -> rusqlite::Result<Value> {
    let since: i64 = c.query_row("SELECT min(at) FROM agent_changes_since", [], |r| r.get(0))?;
    let parse = |text: Option<String>| -> Value {
        text.and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null)
    };
    let changes = c
        .prepare(
            "SELECT id, field, old, value, agent, hlc, at, settled FROM agent_changes
             WHERE task_id = ?1 ORDER BY at DESC, id DESC",
        )?
        .query_map([task], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "field": r.get::<_, String>(1)?,
                "old": parse(r.get(2)?),
                "value": parse(r.get(3)?),
                "agent": r.get::<_, String>(4)?,
                "hlc": r.get::<_, String>(5)?,
                "at": r.get::<_, i64>(6)?,
                "settled": r.get::<_, Option<String>>(7)?,
            }))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(json!({ "since": since, "changes": changes }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{OWNER, TestApp, hlc_at};
    use axum::http::{Method, StatusCode};

    /// Sends a write as an agent, or as the owner with `-`.
    async fn send(app: &TestApp, who: &str, method: Method, uri: &str, body: Value) -> Value {
        let headers = [
            ("x-auth-user", OWNER),
            ("x-auth-agent", who),
            ("x-auth-scope", "read-write"),
        ];
        let (status, out) = app.request_with(method, uri, Some(body), &headers).await;
        assert!(status.is_success(), "{status} {out}");
        out
    }

    async fn patch(app: &TestApp, who: &str, body: Value) {
        send(app, who, Method::PATCH, "/api/v2/tasks/t", body).await;
    }

    async fn history(app: &TestApp, task: &str) -> Value {
        let headers = [
            ("x-auth-user", OWNER),
            ("x-auth-agent", "-"),
            ("x-auth-scope", "read-write"),
        ];
        let uri = format!("/api/v2/tasks/{task}/agent-changes");
        let (status, out) = app.request_with(Method::GET, &uri, None, &headers).await;
        assert_eq!(status, StatusCode::OK, "{out}");
        out
    }

    /// Each change as `field agent old>value settled`.
    async fn lines(app: &TestApp, task: &str) -> Vec<String> {
        history(app, task).await["changes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                format!(
                    "{} {} {}>{} {}",
                    c["field"].as_str().unwrap(),
                    c["agent"].as_str().unwrap(),
                    c["old"],
                    c["value"],
                    c["settled"].as_str().unwrap_or("stands")
                )
            })
            .collect()
    }

    /// A task the owner made, long enough ago that nothing now is part of making it.
    async fn setup() -> TestApp {
        let app = TestApp::with_proxy().await;
        send(
            &app,
            "-",
            Method::POST,
            "/api/v2/spaces",
            json!({"id": "w", "name": "Work"}),
        )
        .await;
        send(
            &app,
            "-",
            Method::POST,
            "/api/v2/tasks",
            json!({"id": "t", "title": "Plan", "priority": 3}),
        )
        .await;
        app
    }

    #[tokio::test]
    async fn an_agents_change_stays_after_it_is_undone_or_written_over() {
        let app = setup().await;
        assert!(lines(&app, "t").await.is_empty(), "his own writes add none");

        patch(&app, "claude", json!({"priority": 1})).await;
        assert_eq!(lines(&app, "t").await, ["priority claude 3>1 stands"]);
        // The short id finds it too.
        assert_eq!(lines(&app, "00000001").await.len(), 1);

        patch(&app, "-", json!({"priority": 3})).await;
        assert_eq!(lines(&app, "t").await, ["priority claude 3>1 undone"]);
        // A later change of his doesn't rewrite that.
        patch(&app, "-", json!({"priority": 2})).await;
        assert_eq!(lines(&app, "t").await, ["priority claude 3>1 undone"]);

        // A field he never set goes back to what a new task has.
        patch(&app, "claude", json!({"due": "2027-01-05"})).await;
        patch(&app, "-", json!({"due": "2027-01-06"})).await;
        patch(&app, "claude", json!({"do_on": "2027-01-02"})).await;
        patch(&app, "-", json!({"do_on": null})).await;
        let mut got = lines(&app, "t").await;
        got.sort();
        assert_eq!(
            got,
            [
                "do_on claude null>\"2027-01-02\" undone",
                "due claude null>\"2027-01-05\" changed",
                "priority claude 3>1 undone",
            ]
        );
    }

    #[tokio::test]
    async fn one_agent_again_is_one_change_and_another_agent_is_its_own() {
        let app = setup().await;
        patch(&app, "claude", json!({"priority": 2})).await;
        patch(&app, "claude", json!({"priority": 1})).await;
        assert_eq!(lines(&app, "t").await, ["priority claude 3>1 stands"]);
        // The same value again is no change.
        patch(&app, "n8n", json!({"priority": 1})).await;
        assert_eq!(lines(&app, "t").await, ["priority claude 3>1 stands"]);

        patch(&app, "n8n", json!({"priority": 4})).await;
        let sorted = async || {
            let mut got = lines(&app, "t").await;
            got.sort();
            got
        };
        let was = "priority claude 3>1 changed";
        assert_eq!(sorted().await, [was, "priority n8n 3>4 stands"]);
        // An agent putting the value back undoes it, as he would.
        patch(&app, "claude", json!({"priority": 3})).await;
        assert_eq!(sorted().await, [was, "priority n8n 3>4 undone"]);
    }

    #[tokio::test]
    async fn a_task_an_agent_made_says_so_once() {
        let app = setup().await;
        send(
            &app,
            "claude",
            Method::POST,
            "/api/v2/tasks",
            json!({"id": "a", "title": "From claude", "priority": 2, "due": "2027-01-05"}),
        )
        .await;
        assert_eq!(lines(&app, "a").await, ["made claude null>null stands"]);
    }

    #[tokio::test]
    async fn a_devices_pushes_settle_by_their_clocks() {
        let app = setup().await;
        patch(&app, "claude", json!({"title": "Plan the week"})).await;
        let push = |hlc: String, value: &str| {
            json!({"client_id": "mac", "changes": [
                {"entity": "task", "id": "t", "field": "title", "value": value, "hlc": hlc}]})
        };
        // Written before the agent's change, and it only arrives now: the agent's stands.
        let old = Hlc {
            ms: 1,
            counter: 0,
            node: "mac".into(),
        }
        .to_string();
        let out = send(
            &app,
            "-",
            Method::POST,
            "/api/v2/sync/push",
            push(old, "Old plan"),
        )
        .await;
        assert_eq!(out["results"][0]["result"], "stale", "{out}");
        assert_eq!(
            lines(&app, "t").await,
            ["title claude \"Plan\">\"Plan the week\" stands"]
        );
        // Undo from a device is an ordinary change back.
        let out = send(
            &app,
            "-",
            Method::POST,
            "/api/v2/sync/push",
            push(hlc_at(5000, "mac"), "Plan"),
        )
        .await;
        assert_eq!(out["results"][0]["result"], "accepted", "{out}");
        assert_eq!(
            lines(&app, "t").await,
            ["title claude \"Plan\">\"Plan the week\" undone"]
        );
    }

    #[tokio::test]
    async fn says_since_when_and_finds_no_unknown_task() {
        let app = setup().await;
        let since = history(&app, "t").await["since"].as_i64().unwrap();
        let now = crate::hlc::wall_ms() as i64;
        assert!((now - 60_000..=now).contains(&since), "{since} {now}");
        let headers = [("x-auth-user", OWNER), ("x-auth-scope", "read-write")];
        let (status, _) = app
            .request_with(
                Method::GET,
                "/api/v2/tasks/nope/agent-changes",
                None,
                &headers,
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[test]
    fn unset_fields_match_a_new_task() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("web/src/lib/test/schema.json");
        let schema: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        for (field, value) in schema["task"].as_object().unwrap() {
            assert_eq!(&unset(field), value, "{field}");
        }
    }
}
