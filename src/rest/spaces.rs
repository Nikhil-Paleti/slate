//! `/api/v2/spaces`: things he keeps coming back to, with
//! next step and time. Any number can be active.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Fields, create, not_found, remove, update};
use crate::auth::Caller;
use crate::engine::Engine;
use crate::error::ApiResult;
use crate::model::Entity;
use crate::spaces;

pub fn routes() -> Router<Engine> {
    Router::new()
        .route("/api/v2/spaces", get(list).post(post))
        .route("/api/v2/spaces/{id}", get(one).patch(patch).delete(delete))
}

async fn fetch(engine: &Engine, id: String) -> ApiResult<Json<Value>> {
    engine
        .db
        .call(move |c| Ok(spaces::read(c, &id)?))
        .await?
        .map(Json)
        .ok_or_else(|| not_found(Entity::Space))
}

#[derive(Debug, Deserialize)]
struct ListQuery {
    state: Option<String>,
}

/// `GET /api/v2/spaces[?state=active]`: active first, then someday, then
/// archived.
async fn list(State(engine): State<Engine>, Query(q): Query<ListQuery>) -> ApiResult<Json<Value>> {
    let rows = engine
        .db
        .call(move |c| Ok(spaces::list(c, q.state.as_deref())?))
        .await?;
    Ok(Json(json!({ "spaces": rows })))
}

async fn one(State(engine): State<Engine>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    fetch(&engine, id).await
}

/// `POST /api/v2/spaces` with `name`. A new space starts as someday.
async fn post(
    State(engine): State<Engine>,
    caller: Caller,
    Json(body): Json<Fields>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let defaults = [
        ("why", json!("")),
        ("notes", json!("")),
        ("state", json!("someday")),
        ("color", json!("")),
        ("icon", json!("")),
        ("position", json!("")),
        ("deleted", json!(false)),
    ];
    let id = create(
        &engine,
        caller.author(),
        Entity::Space,
        body,
        &defaults,
        &["name"],
    )
    .await?;
    Ok((StatusCode::CREATED, fetch(&engine, id).await?))
}

async fn patch(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
    Json(body): Json<Fields>,
) -> ApiResult<Json<Value>> {
    update(&engine, caller.author(), Entity::Space, id.clone(), body).await?;
    fetch(&engine, id).await
}

async fn delete(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    remove(&engine, caller.author(), Entity::Space, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use crate::testutil::TestApp;
    use axum::http::{Method, StatusCode};
    use serde_json::json;

    async fn made(app: &TestApp, at: &str, body: serde_json::Value) {
        let (status, body) = app.post(at, body).await;
        assert_eq!(status, StatusCode::CREATED, "{at}: {body}");
    }

    #[tokio::test]
    async fn a_space_gathers_its_topics_tasks_and_habits() {
        let app = TestApp::new().await;
        made(&app, "/api/v2/spaces", json!({"id": "w", "name": "Work"})).await;
        made(
            &app,
            "/api/v2/spaces",
            json!({"id": "p", "name": "Personal"}),
        )
        .await;
        let (status, rl) = app
            .post(
                "/api/v2/spaces",
                json!({"id": "rl", "name": "RL", "why": "Better policies at work"}),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{rl}");
        assert_eq!(rl["state"], "someday");
        assert_eq!(rl["next_task"], json!(null));

        // A topic at work, its task, a personal task of its own and a habit.
        made(
            &app,
            "/api/v2/topics",
            json!({"id": "pr", "name": "PPO", "space_id": "rl"}),
        )
        .await;
        made(
            &app,
            "/api/v2/tasks",
            json!({"id": "a", "topic_id": "pr", "title": "Read the paper", "status": "todo", "estimate": 60, "do_on": "2026-12-21"}),
        )
        .await;
        made(
            &app,
            "/api/v2/tasks",
            json!({"id": "b", "title": "Train a cartpole", "space_id": "rl", "status": "done"}),
        )
        .await;
        made(
            &app,
            "/api/v2/habits",
            json!({"id": "h", "name": "Read an RL paper", "space_id": "rl"}),
        )
        .await;
        made(
            &app,
            "/api/v2/tasks",
            json!({"id": "c", "title": "Unrelated", "status": "todo", "estimate": 15, "do_on": "2026-12-21"}),
        )
        .await;

        // A note on the space is no work: it counts as a note, never a task.
        made(
            &app,
            "/api/v2/tasks",
            json!({"id": "n", "title": "Sutton and Barto", "space_id": "rl", "status": null}),
        )
        .await;

        let (_, rl) = app.get("/api/v2/spaces/rl").await;
        assert_eq!(
            rl["counts"],
            json!({"open_tasks": 1, "done_tasks": 1, "topics": 1, "habits": 1, "open_notes": 1})
        );
        assert_eq!(rl["next_task"]["id"], "a");
        assert_eq!(rl["next_task"]["short_id"], "00000001");
        assert!(rl["last_active_at"].is_i64(), "the done task counts: {rl}");

        // A topic brings its tasks and notes to every space it's in.
        made(
            &app,
            "/api/v2/spaces",
            json!({"id": "papers", "name": "Papers"}),
        )
        .await;
        made(
            &app,
            "/api/v2/tasks",
            json!({"id": "pn", "title": "PPO blog post", "topic_id": "pr", "status": null}),
        )
        .await;
        let share = json!({"spaces": ["rl", "papers"]});
        app.request(Method::PATCH, "/api/v2/topics/pr", Some(share))
            .await;
        for (space, notes) in [("rl", 2), ("papers", 1)] {
            let (_, i) = app.get(&format!("/api/v2/spaces/{space}")).await;
            assert_eq!(i["counts"]["open_tasks"], 1, "{i}");
            assert_eq!(i["counts"]["open_notes"], notes, "{i}");
            assert_eq!(i["next_task"]["id"], "a");
            let uri = format!("/api/v2/tasks?notes=only&space={space}");
            let (_, found) = app.get(&uri).await;
            assert_eq!(found["tasks"].as_array().unwrap().len(), notes);
        }

        // Archived, it takes them out of the open counts and the next step.
        let away = json!({"archived_at": 1_800_000_000_000_i64});
        app.request(Method::PATCH, "/api/v2/topics/pr", Some(away))
            .await;
        let (_, rl) = app.get("/api/v2/spaces/rl").await;
        assert_eq!(
            rl["counts"],
            json!({"open_tasks": 0, "done_tasks": 1, "topics": 0, "habits": 1, "open_notes": 1})
        );
        assert_eq!(rl["next_task"], json!(null));
        let back = json!({"archived_at": null, "spaces": ["rl"]});
        app.request(Method::PATCH, "/api/v2/topics/pr", Some(back))
            .await;

        // A task in a topic can't be given another space.
        made(
            &app,
            "/api/v2/spaces",
            json!({"id": "k", "name": "Kernels"}),
        )
        .await;
        let (status, body) = app
            .request(
                Method::PATCH,
                "/api/v2/tasks/a",
                Some(json!({"space_id": "k"})),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(body["error"]["code"], "space_follows_topic");
        let (_, k) = app.get("/api/v2/spaces/k").await;
        assert_eq!(k["counts"]["open_tasks"], 0);

        let (status, _) = app
            .post("/api/v2/tasks", json!({"title": "x", "space_id": "nope"}))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn a_task_in_a_topic_goes_by_the_topic_alone() {
        let app = TestApp::new().await;
        made(
            &app,
            "/api/v2/spaces",
            json!({"id": "p", "name": "Personal"}),
        )
        .await;
        made(
            &app,
            "/api/v2/spaces",
            json!({"id": "k", "name": "Kernels"}),
        )
        .await;
        app.loose_topic("bare", "Bare").await;
        made(
            &app,
            "/api/v2/tasks",
            json!({"id": "t", "title": "t", "status": "todo", "estimate": 30, "do_on": "2026-12-21"}),
        )
        .await;
        // A row from before follow_topic kept its own space when it
        // lost the race with a newer set: in a topic with none.
        app.engine
            .write(crate::engine::Author::user("dev"), |w| {
                w.tx().execute(
                    "UPDATE tasks SET topic_id = 'bare', space_id = 'k' WHERE id = 't'",
                    [],
                )?;
                Ok(())
            })
            .await
            .unwrap();
        let (_, k) = app.get("/api/v2/spaces/k").await;
        assert_eq!(k["counts"]["open_tasks"], 0, "{k}");
        let (_, listed) = app.get("/api/v2/tasks?space=k").await;
        assert_eq!(listed["tasks"], json!([]));
        let (_, task) = app.get("/api/v2/tasks/t").await;
        assert_eq!(task["topic_id"], "bare");
    }

    #[tokio::test]
    async fn any_number_can_be_active() {
        let app = TestApp::new().await;
        for id in ["a", "b", "c", "d", "e"] {
            made(
                &app,
                "/api/v2/spaces",
                json!({"id": id, "name": id.to_uppercase(), "state": "active"}),
            )
            .await;
        }
        made(&app, "/api/v2/spaces", json!({"id": "f", "name": "F"})).await;
        let (status, e) = app
            .request(
                Method::PATCH,
                "/api/v2/spaces/f",
                Some(json!({"state": "active"})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{e}");

        let (status, _) = app
            .request(
                Method::PATCH,
                "/api/v2/spaces/a",
                Some(json!({"state": "archived"})),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        let (_, list) = app.get("/api/v2/spaces").await;
        let names: Vec<&str> = list["spaces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            ["B", "C", "D", "E", "F", "A"],
            "active first, then archived"
        );
        let (_, active) = app.get("/api/v2/spaces?state=active").await;
        assert_eq!(active["spaces"].as_array().unwrap().len(), 5);
    }
}
