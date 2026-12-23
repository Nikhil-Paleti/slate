//! Puts back rules a device can break while it is offline, after every
//! push and API write, as slate's own changes so every device learns them:
//!
//! - a task stays in its own space's projects: a project in another space
//!   comes off it;
//! - a note lives on a project or in an interest: one with neither turns back
//!   into a task, so it lands in its space's Inbox;
//! - a note is no work: it keeps no estimate, day or time.
//!
//! Rows the same write touched are left alone: a device may send a row's
//! fields over more than one push, and the rest is on its way. Such a row
//! is put right by a later write, if it still needs it.

use rusqlite::{Transaction, params};
use serde_json::Value;

use std::collections::HashSet;

use crate::engine::{Author, apply};
use crate::hlc::Clock;
use crate::model::{Entity, Writer};

/// Live tasks that break a rule above, as (id, field, value to set).
const BROKEN: &[(&str, &str, &str)] = &[
    (
        "SELECT t.id FROM tasks t JOIN projects p ON p.id = t.project_id AND p.deleted = 0
         WHERE t.deleted = 0 AND t.space_id IS NOT NULL AND p.space_id IS NOT t.space_id",
        "project_id",
        "null",
    ),
    (
        "SELECT id FROM tasks WHERE deleted = 0 AND kind = 'note'
           AND project_id IS NULL AND interest_id IS NULL
           AND NOT EXISTS (SELECT 1 FROM areaitems a
                           WHERE a.task_id = tasks.id AND a.deleted = 0)",
        "kind",
        "\"task\"",
    ),
    (
        "SELECT id FROM tasks WHERE deleted = 0 AND kind = 'note' AND estimate IS NOT NULL",
        "estimate",
        "null",
    ),
    (
        "SELECT id FROM tasks WHERE deleted = 0 AND kind = 'note' AND do_on IS NOT NULL",
        "do_on",
        "null",
    ),
    (
        "SELECT id FROM tasks WHERE deleted = 0 AND kind = 'note' AND do_at IS NOT NULL",
        "do_at",
        "null",
    ),
];

/// Repairs what [`BROKEN`] finds, leaving out tasks with a change after
/// `since` (this write's own). In order: a project coming off can leave a
/// note with no home.
pub fn repair(
    tx: &Transaction<'_>,
    clock: &mut Clock,
    wall: u64,
    since: i64,
) -> anyhow::Result<()> {
    let touched: HashSet<String> = tx
        .prepare_cached(
            "SELECT DISTINCT entity_id FROM changes WHERE entity = 'task' AND seq > ?1",
        )?
        .query_map(params![since], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    for (select, field, value) in BROKEN {
        let value: Value = serde_json::from_str(value)?;
        let ids: Vec<String> = tx
            .prepare_cached(select)?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        for id in ids.into_iter().filter(|id| !touched.contains(id)) {
            let stamp = clock.tick(wall);
            apply(
                tx,
                Entity::Task,
                &id,
                field,
                &value,
                &stamp,
                (Writer::Server, &Author::server()),
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::testutil::{TestApp, hlc_at};
    use serde_json::{Value, json};

    async fn push(app: &TestApp, at: u64, changes: &[(&str, &str, &str, Value)]) {
        let changes: Vec<Value> = changes
            .iter()
            .enumerate()
            .map(|(n, (entity, id, field, value))| {
                json!({"entity": entity, "id": id, "field": field, "value": value,
                       "hlc": hlc_at(at + n as u64, "phone")})
            })
            .collect();
        let (_, out) = app
            .post(
                "/api/sync/push",
                json!({"client_id": "phone", "changes": changes}),
            )
            .await;
        for r in out["results"].as_array().unwrap() {
            assert_eq!(r["result"], "accepted", "{out}");
        }
    }

    async fn row(app: &TestApp, id: &'static str) -> Value {
        app.engine
            .db
            .call(move |c| {
                Ok(c.query_row(
                    "SELECT json_object('kind', kind, 'project_id', project_id,
                        'estimate', estimate, 'do_on', do_on, 'do_at', do_at)
                     FROM tasks WHERE id = ?1",
                    [id],
                    |r| r.get::<_, String>(0),
                )?)
            })
            .await
            .map(|s| serde_json::from_str(&s).unwrap())
            .unwrap()
    }

    #[tokio::test]
    async fn a_later_write_puts_back_what_a_device_broke() {
        let app = TestApp::new().await;
        push(
            &app,
            0,
            &[
                ("space", "w", "name", json!("Work")),
                ("space", "w", "key", json!("WRK")),
                ("space", "p", "name", json!("Personal")),
                ("space", "p", "key", json!("PER")),
                ("project", "launch", "space_id", json!("w")),
                ("project", "launch", "name", json!("Launch")),
                // A task in Personal holding Work's project.
                ("task", "a", "space_id", json!("p")),
                ("task", "a", "project_id", json!("launch")),
                // A note with no home.
                ("task", "n", "space_id", json!("w")),
                ("task", "n", "kind", json!("note")),
                // A note with a home, still planned like a task.
                ("task", "m", "space_id", json!("w")),
                ("task", "m", "project_id", json!("launch")),
                ("task", "m", "estimate", json!(30)),
                ("task", "m", "do_on", json!("2026-12-21")),
                ("task", "m", "do_at", json!("09:00")),
                ("task", "m", "kind", json!("note")),
                // A good task.
                ("task", "ok", "space_id", json!("w")),
                ("task", "ok", "project_id", json!("launch")),
                ("task", "ok", "estimate", json!(30)),
            ],
        )
        .await;
        // The push that made them leaves them: more may be on its way.
        assert_eq!(row(&app, "n").await["kind"], "note");
        assert_eq!(row(&app, "a").await["project_id"], "launch");

        push(&app, 100, &[("task", "other", "space_id", json!("w"))]).await;
        assert_eq!(row(&app, "a").await["project_id"], json!(null));
        assert_eq!(row(&app, "n").await["kind"], "task");
        assert_eq!(
            row(&app, "m").await,
            json!({"kind": "note", "project_id": "launch", "estimate": null,
                   "do_on": null, "do_at": null})
        );
        assert_eq!(
            row(&app, "ok").await,
            json!({"kind": "task", "project_id": "launch", "estimate": 30,
                   "do_on": null, "do_at": null})
        );
        // Devices hear of it as slate's own changes.
        let (_, pull) = app.get("/api/sync/pull?since=0").await;
        let by_server = pull["changes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["entity"] == "task" && c["hlc"].as_str().unwrap().ends_with("-server"))
            .filter(|c| c["field"] != "short_id")
            .count();
        assert_eq!(by_server, 5);
    }
}
