//! Closing a topic he's finished with, and reopening it when there's more
//! to do, the same way the app does (web/src/lib/closing.ts). A closed topic
//! is done (or canceled) and archived; a closed space is `archived`. What's
//! in one keeps its own status, so it all comes back as it was.
//!
//! A new open task in a closed topic or space reopens it, or it would be out
//! of sight from the start. Only a task someone makes does: a note is for
//! keeping, and a change that arrives through sync is left as it is, since
//! the device that sent it may not have known.

use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};

use crate::engine::LocalWriter;
use crate::error::ApiError;
use crate::model::Entity;
use crate::rest::Fields;
use crate::space_items;

fn is_closed(status: &str) -> bool {
    matches!(status, "done" | "canceled")
}

/// Puts what `closed` in a change to the topic `id` stands for in its place:
/// the topic's status and `archived_at`. A status sent beside it says which
/// way it closed, or what it reopens as. Returns what `closed` said.
pub fn topic_fields(
    c: &rusqlite::Connection,
    id: &str,
    body: &mut Fields,
) -> anyhow::Result<Option<bool>> {
    let close = match body.remove("closed") {
        None => return Ok(None),
        Some(Value::Bool(b)) => b,
        Some(_) => return Err(bad("closed must be true or false")),
    };
    let (status, archived_at): (String, Option<i64>) = c.query_row(
        "SELECT status, archived_at FROM topics WHERE id = ?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    match body.get("status").and_then(Value::as_str) {
        Some(given) if is_closed(given) != close => {
            return Err(bad(match close {
                true => "a closed topic is done or canceled",
                false => "an open topic is planned, active or paused",
            }));
        }
        Some(_) => {}
        None if is_closed(&status) != close => {
            let to = if close { "done" } else { "active" };
            body.insert("status".into(), json!(to));
        }
        None => {}
    }
    if archived_at.is_some() != close {
        let at = close.then(crate::timer::now_ms);
        body.insert("archived_at".into(), json!(at));
    }
    Ok(Some(close))
}

fn bad(why: &str) -> anyhow::Error {
    ApiError::BadRequest(why.into()).into()
}

/// Opens the main space of the topic `id` when every space it's in is closed,
/// which would keep the topic out of sight: for an agent limited to some
/// spaces, the first of its own. Returns the space's name.
pub fn open_topic_space_in(w: &mut LocalWriter<'_>, id: &str) -> anyhow::Result<Option<String>> {
    let all = space_items::topic_all("p");
    open_space_in(
        w,
        &format!("SELECT {all} FROM topics p WHERE p.id = ?1"),
        id,
    )
}

/// Opens the first of the spaces `all` finds for `?1`, the row `id` (main
/// first), if they're all closed.
fn open_space_in(w: &mut LocalWriter<'_>, all: &str, id: &str) -> anyhow::Result<Option<String>> {
    let spaces: String = w.tx().query_row(all, [id], |r| r.get(0))?;
    let spaces: Vec<String> = serde_json::from_str(&spaces)?;
    let state = |space: &str| -> rusqlite::Result<(String, bool)> {
        w.tx().query_row(
            "SELECT name, state = 'archived' FROM spaces WHERE id = ?1",
            [space],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    };
    // The main one is closed only when all of them are.
    let Some(main) = spaces.first() else {
        return Ok(None);
    };
    if !state(main)?.1 {
        return Ok(None);
    }
    let mut may = spaces
        .iter()
        .filter(|s| w.only().is_none_or(|o| o.contains(s)));
    let Some(space) = may.next().cloned() else {
        return Ok(None);
    };
    let (name, _) = state(&space)?;
    w.set(Entity::Space, &space, "state", json!("active"))?;
    Ok(Some(name))
}

/// Changes the task `id`, and when that makes an open task of a note, opens
/// what it's in like a new one does. Returns the names of what it reopened.
pub fn update_task_in(
    w: &mut LocalWriter<'_>,
    id: &str,
    body: Fields,
) -> anyhow::Result<Vec<String>> {
    let was_note: bool = body.get("status").is_some_and(|s| !s.is_null())
        && w.tx().query_row(
            "SELECT EXISTS (SELECT 1 FROM tasks WHERE id = ?1 AND status IS NULL)",
            [id],
            |r| r.get(0),
        )?;
    crate::rest::update_in(w, Entity::Task, id, body)?;
    match was_note {
        true => reopen_home_in(w, id),
        false => Ok(Vec::new()),
    }
}

/// Reopens the topic and the space the new task `id` went in, when they're
/// closed and the task is open, but none an agent limited to some spaces
/// can't see. Returns the names of what it reopened.
pub fn reopen_home_in(w: &mut LocalWriter<'_>, id: &str) -> anyhow::Result<Vec<String>> {
    let only = w.only().map(|o| json!(o).to_string());
    // Archived itself or with its parent, it's out of sight anyway.
    let topic: Option<Option<String>> = w
        .tx()
        .query_row(
            &format!(
                "SELECT (SELECT p.id FROM topics p WHERE p.id = t.topic_id AND p.deleted = 0
                           AND (?2 IS NULL OR {}))
             FROM tasks t LEFT JOIN tasks up ON up.id = t.parent_id
             WHERE t.id = ?1 AND t.status NOT IN ('done', 'canceled')
               AND t.archived_at IS NULL AND up.archived_at IS NULL",
                space_items::topic_in_any("p", "?2")
            ),
            params![id, only],
            |r| r.get(0),
        )
        .optional()?;
    let Some(topic) = topic else {
        return Ok(Vec::new());
    };
    let mut names = Vec::new();
    if let Some(topic) = topic {
        let mut fields = Fields::new();
        fields.insert("closed".into(), json!(false));
        topic_fields(w.tx(), &topic, &mut fields)?;
        if !fields.is_empty() {
            for (field, value) in fields {
                w.set(Entity::Topic, &topic, &field, value)?;
            }
            names.push(w.tx().query_row(
                "SELECT name FROM topics WHERE id = ?1",
                params![topic],
                |r| r.get(0),
            )?);
        }
    }
    let all = space_items::task_all("t");
    names.extend(open_space_in(
        w,
        &format!("SELECT {all} FROM tasks t WHERE t.id = ?1"),
        id,
    )?);
    Ok(names)
}

#[cfg(test)]
mod tests {
    use crate::testutil::TestApp;
    use axum::http::{Method, StatusCode};
    use serde_json::{Value, json};

    /// Shed in Home and Garden with an open task, and Attic in Home alone.
    async fn seed() -> TestApp {
        let app = TestApp::new().await;
        for (uri, body) in [
            ("/api/v2/spaces", json!({"id": "p", "name": "Personal"})),
            (
                "/api/v2/spaces",
                json!({"id": "home", "name": "Home", "state": "active"}),
            ),
            (
                "/api/v2/spaces",
                json!({"id": "garden", "name": "Garden", "state": "active"}),
            ),
            (
                "/api/v2/topics",
                json!({"id": "shed", "name": "Shed", "spaces": ["home", "garden"]}),
            ),
            (
                "/api/v2/topics",
                json!({"id": "attic", "name": "Attic", "spaces": ["home"]}),
            ),
            (
                "/api/v2/tasks",
                json!({"id": "roof", "title": "Fix the roof", "topic_id": "shed"}),
            ),
        ] {
            let (status, out) = app.post(uri, body).await;
            assert_eq!(status, StatusCode::CREATED, "{out}");
        }
        app
    }

    async fn patch(app: &TestApp, uri: &str, body: Value) -> Value {
        let (status, out) = app.request(Method::PATCH, uri, Some(body)).await;
        assert_eq!(status, StatusCode::OK, "{out}");
        out
    }

    async fn add(app: &TestApp, body: Value) -> Value {
        let mut task = json!({"title": "More"});
        for (k, v) in body.as_object().unwrap() {
            task[k] = v.clone();
        }
        let (status, out) = app.post("/api/v2/tasks", task).await;
        assert_eq!(status, StatusCode::CREATED, "{out}");
        out
    }

    async fn states(app: &TestApp) -> Vec<String> {
        let mut out = Vec::new();
        for id in ["home", "garden"] {
            let (_, i) = app.get(&format!("/api/v2/spaces/{id}")).await;
            out.push(i["state"].as_str().unwrap().to_owned());
        }
        out
    }

    #[tokio::test]
    async fn a_topic_closes_and_reopens_with_its_tasks_as_they_were() {
        let app = seed().await;
        let shed = patch(&app, "/api/v2/topics/shed", json!({"closed": true})).await;
        assert_eq!(
            (&shed["status"], &shed["closed"]),
            (&json!("done"), &json!(true))
        );
        assert!(shed["archived_at"].is_i64(), "{shed}");
        let (_, roof) = app.get("/api/v2/tasks/roof").await;
        assert_eq!(
            (&roof["archived"], &roof["status"]),
            (&json!(true), &json!("backlog"))
        );
        // Again changes nothing.
        let again = patch(
            &app,
            "/api/v2/topics/shed",
            json!({"closed": true, "name": "Tool shed"}),
        )
        .await;
        assert_eq!(again["archived_at"], shed["archived_at"]);

        let shed = patch(&app, "/api/v2/topics/shed", json!({"closed": false})).await;
        assert_eq!(
            (&shed["status"], &shed["closed"]),
            (&json!("active"), &json!(false))
        );
        assert_eq!(shed["archived_at"], Value::Null);

        // A status beside it says how; one that disagrees is refused.
        let shed = patch(
            &app,
            "/api/v2/topics/shed",
            json!({"closed": true, "status": "canceled"}),
        )
        .await;
        assert_eq!(shed["status"], "canceled");
        for body in [
            json!({"closed": true, "status": "active"}),
            json!({"closed": false, "status": "done"}),
            json!({"closed": 1}),
        ] {
            let (status, _) = app
                .request(Method::PATCH, "/api/v2/topics/shed", Some(body))
                .await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
        }
    }

    #[tokio::test]
    async fn reopening_a_topic_opens_its_main_space_when_all_are_closed() {
        let app = seed().await;
        patch(&app, "/api/v2/spaces/home", json!({"state": "archived"})).await;
        patch(&app, "/api/v2/topics/shed", json!({"closed": true})).await;
        patch(&app, "/api/v2/topics/shed", json!({"closed": false})).await;
        assert_eq!(states(&app).await, ["archived", "active"], "Garden is open");
        patch(&app, "/api/v2/spaces/garden", json!({"state": "archived"})).await;
        let shed = patch(&app, "/api/v2/topics/shed", json!({"closed": false})).await;
        assert_eq!(states(&app).await, ["active", "archived"]);
        assert_eq!(shed["archived"], false);
    }

    #[tokio::test]
    async fn a_new_open_task_reopens_what_it_goes_in() {
        let app = seed().await;
        let closed = async |uri: &str| app.get(uri).await.1["closed"] == true;
        patch(&app, "/api/v2/topics/shed", json!({"closed": true})).await;
        // Notes and finished work are for the record.
        add(&app, json!({"topic_id": "shed", "status": null})).await;
        let t = add(&app, json!({"topic_id": "shed", "status": "done"})).await;
        assert!(t.get("reopened").is_none(), "{t}");
        assert!(closed("/api/v2/topics/shed").await);
        // A note that becomes work counts like a new task.
        let n = add(&app, json!({"topic_id": "shed", "status": null})).await;
        let uri = format!("/api/v2/tasks/{}", n["id"].as_str().unwrap());
        let n = patch(&app, &uri, json!({"title": "Still a note"})).await;
        assert!(n.get("reopened").is_none(), "{n}");
        let n = patch(
            &app,
            &uri,
            json!({"status": "backlog", "estimate": 30, "do_on": "2026-12-21"}),
        )
        .await;
        assert_eq!(n["reopened"], json!(["Shed"]));
        patch(&app, "/api/v2/topics/shed", json!({"closed": true})).await;
        let t = add(&app, json!({"topic_id": "shed"})).await;
        assert_eq!(t["reopened"], json!(["Shed"]));
        assert_eq!(t["archived"], false);
        assert!(!closed("/api/v2/topics/shed").await);
        // Into an open one there's nothing to say.
        let t = add(&app, json!({"topic_id": "shed"})).await;
        assert!(t.get("reopened").is_none(), "{t}");

        // A topic that was only done, as older versions left it.
        patch(&app, "/api/v2/topics/attic", json!({"status": "done"})).await;
        let t = add(&app, json!({"topic_id": "attic"})).await;
        assert_eq!(t["reopened"], json!(["Attic"]));

        // A closed space opens for a task right in it, or in a topic it took along.
        patch(&app, "/api/v2/spaces/home", json!({"state": "archived"})).await;
        let t = add(&app, json!({"spaces": ["home"]})).await;
        assert_eq!(t["reopened"], json!(["Home"]));
        patch(&app, "/api/v2/spaces/home", json!({"state": "archived"})).await;
        let t = add(&app, json!({"topic_id": "attic"})).await;
        assert_eq!(t["reopened"], json!(["Home"]));
        assert_eq!(states(&app).await, ["active", "active"]);

        // A subtask counts, but not under an archived parent.
        patch(&app, "/api/v2/topics/shed", json!({"closed": true})).await;
        let t = add(&app, json!({"parent_id": "roof"})).await;
        assert_eq!(t["reopened"], json!(["Shed"]));
        patch(&app, "/api/v2/topics/shed", json!({"closed": true})).await;
        patch(
            &app,
            "/api/v2/tasks/roof",
            json!({"archived_at": 1_800_000_000_000_i64}),
        )
        .await;
        let t = add(&app, json!({"parent_id": "roof"})).await;
        assert!(t.get("reopened").is_none(), "{t}");
    }
}
