//! `/api/interests`: things he keeps coming back to, with their spaces,
//! next step and time. Any number can be active; each one's budget counts
//! in its spaces' weeks (`/api/spaces/{id}/week`), which say when he's over.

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
use crate::interests;
use crate::model::Entity;

pub fn routes() -> Router<Engine> {
    Router::new()
        .route("/api/interests", get(list).post(post))
        .route("/api/interests/{id}", get(one).patch(patch).delete(delete))
}

async fn fetch(engine: &Engine, id: String) -> ApiResult<Json<Value>> {
    engine
        .db
        .call(move |c| Ok(interests::read(c, &id)?))
        .await?
        .map(Json)
        .ok_or_else(|| not_found(Entity::Interest))
}

#[derive(Debug, Deserialize)]
struct ListQuery {
    state: Option<String>,
}

/// `GET /api/interests[?state=active]`: active first, then someday, then
/// archived.
async fn list(State(engine): State<Engine>, Query(q): Query<ListQuery>) -> ApiResult<Json<Value>> {
    let rows = engine
        .db
        .call(move |c| Ok(interests::list(c, q.state.as_deref())?))
        .await?;
    Ok(Json(json!({ "interests": rows })))
}

async fn one(State(engine): State<Engine>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    fetch(&engine, id).await
}

/// `POST /api/interests` with `name`. A new interest starts as someday.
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
        ("budget", Value::Null),
        ("deleted", json!(false)),
    ];
    let id = create(
        &engine,
        caller.author(),
        Entity::Interest,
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
    update(&engine, caller.author(), Entity::Interest, id.clone(), body).await?;
    fetch(&engine, id).await
}

async fn delete(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    remove(&engine, caller.author(), Entity::Interest, id).await?;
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
    async fn an_interest_gathers_its_projects_tasks_and_habits() {
        let app = TestApp::new().await;
        made(
            &app,
            "/api/spaces",
            json!({"id": "w", "name": "Work", "key": "WRK"}),
        )
        .await;
        made(
            &app,
            "/api/spaces",
            json!({"id": "p", "name": "Personal", "key": "PER"}),
        )
        .await;
        let (status, rl) = app
            .post(
                "/api/interests",
                json!({"id": "rl", "name": "RL", "why": "Better policies at work"}),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{rl}");
        assert_eq!(rl["state"], "someday");
        assert_eq!(rl["spaces"], json!([]));
        assert_eq!(rl["next_task"], json!(null));

        // A project at work, its task, a personal task of its own and a habit.
        made(
            &app,
            "/api/projects",
            json!({"id": "pr", "space_id": "w", "name": "PPO", "interest_id": "rl"}),
        )
        .await;
        made(
            &app,
            "/api/tasks",
            json!({"id": "a", "space_id": "w", "project_id": "pr", "title": "Read the paper", "status": "todo", "estimate": 60}),
        )
        .await;
        made(
            &app,
            "/api/tasks",
            json!({"id": "b", "space_id": "p", "title": "Train a cartpole", "interest_id": "rl", "status": "done"}),
        )
        .await;
        made(
            &app,
            "/api/habits",
            json!({"id": "h", "space_id": "p", "name": "Read an RL paper", "interest_id": "rl"}),
        )
        .await;
        made(
            &app,
            "/api/tasks",
            json!({"id": "c", "space_id": "w", "title": "Unrelated", "status": "todo", "estimate": 15}),
        )
        .await;

        // A note on the interest is no work: it counts as a note, never a task.
        made(
            &app,
            "/api/tasks",
            json!({"id": "n", "space_id": "p", "title": "Sutton and Barto", "interest_id": "rl", "status": "todo", "kind": "note"}),
        )
        .await;

        let (_, rl) = app.get("/api/interests/rl").await;
        assert_eq!(
            rl["spaces"],
            json!(["WRK", "PER"]),
            "in the order the spaces were made"
        );
        assert_eq!(
            rl["counts"],
            json!({"open_tasks": 1, "done_tasks": 1, "projects": 1, "habits": 1, "open_notes": 1})
        );
        assert_eq!(rl["next_task"]["id"], "a");
        assert_eq!(rl["next_task"]["identifier"], "WRK-1");
        assert!(rl["last_active_at"].is_i64(), "the done task counts: {rl}");

        // A topic brings its tasks and notes to every area it's in.
        made(
            &app,
            "/api/interests",
            json!({"id": "papers", "name": "Papers"}),
        )
        .await;
        made(
            &app,
            "/api/tasks",
            json!({"id": "pn", "space_id": "w", "title": "PPO blog post", "project_id": "pr", "status": "todo", "kind": "note"}),
        )
        .await;
        let share = json!({"areas": ["rl", "papers"]});
        app.request(Method::PATCH, "/api/projects/pr", Some(share))
            .await;
        for (area, notes) in [("rl", 2), ("papers", 1)] {
            let (_, i) = app.get(&format!("/api/interests/{area}")).await;
            assert_eq!(i["counts"]["open_tasks"], 1, "{i}");
            assert_eq!(i["counts"]["open_notes"], notes, "{i}");
            assert_eq!(i["next_task"]["id"], "a");
            let uri = format!("/api/tasks?kind=note&interest={area}");
            let (_, found) = app.get(&uri).await;
            assert_eq!(found["tasks"].as_array().unwrap().len(), notes);
        }

        // Archived, it takes them out of the open counts and the next step.
        let away = json!({"archived_at": 1_800_000_000_000_i64});
        app.request(Method::PATCH, "/api/projects/pr", Some(away))
            .await;
        let (_, rl) = app.get("/api/interests/rl").await;
        assert_eq!(
            rl["counts"],
            json!({"open_tasks": 0, "done_tasks": 1, "projects": 0, "habits": 1, "open_notes": 1})
        );
        assert_eq!(rl["next_task"], json!(null));
        let back = json!({"archived_at": null, "areas": ["rl"]});
        app.request(Method::PATCH, "/api/projects/pr", Some(back))
            .await;

        // A task in a project can't be given another interest.
        made(
            &app,
            "/api/interests",
            json!({"id": "k", "name": "Kernels"}),
        )
        .await;
        let (status, body) = app
            .request(
                Method::PATCH,
                "/api/tasks/a",
                Some(json!({"interest_id": "k"})),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(body["error"]["code"], "interest_follows_project");
        let (_, k) = app.get("/api/interests/k").await;
        assert_eq!(k["counts"]["open_tasks"], 0);

        let (status, _) = app
            .post(
                "/api/tasks",
                json!({"space_id": "w", "title": "x", "interest_id": "nope"}),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn a_task_in_a_project_goes_by_the_project_alone() {
        let app = TestApp::new().await;
        made(
            &app,
            "/api/spaces",
            json!({"id": "p", "name": "Personal", "key": "PER"}),
        )
        .await;
        made(
            &app,
            "/api/interests",
            json!({"id": "k", "name": "Kernels"}),
        )
        .await;
        app.loose_topic("bare", "p", "Bare").await;
        made(
            &app,
            "/api/tasks",
            json!({"id": "t", "space_id": "p", "title": "t", "status": "todo", "estimate": 30}),
        )
        .await;
        // A row from before follow_project kept its own interest when it
        // lost the race with a newer set: in a project with none.
        app.engine
            .write(crate::engine::Author::user("dev"), |w| {
                w.tx().execute(
                    "UPDATE tasks SET project_id = 'bare', interest_id = 'k' WHERE id = 't'",
                    [],
                )?;
                Ok(())
            })
            .await
            .unwrap();
        let (_, k) = app.get("/api/interests/k").await;
        assert_eq!(k["counts"]["open_tasks"], 0, "{k}");
        let (_, listed) = app.get("/api/tasks?interest=k").await;
        assert_eq!(listed["tasks"], json!([]));
        let (_, task) = app.get("/api/tasks/t").await;
        assert_eq!(task["project_id"], "bare");
    }

    #[tokio::test]
    async fn any_number_can_be_active() {
        let app = TestApp::new().await;
        for id in ["a", "b", "c", "d", "e"] {
            made(
                &app,
                "/api/interests",
                json!({"id": id, "name": id.to_uppercase(), "state": "active"}),
            )
            .await;
        }
        made(&app, "/api/interests", json!({"id": "f", "name": "F"})).await;
        let (status, e) = app
            .request(
                Method::PATCH,
                "/api/interests/f",
                Some(json!({"state": "active"})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{e}");

        let (status, _) = app
            .request(
                Method::PATCH,
                "/api/interests/a",
                Some(json!({"state": "archived"})),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        let (_, list) = app.get("/api/interests").await;
        let names: Vec<&str> = list["interests"]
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
        let (_, active) = app.get("/api/interests?state=active").await;
        assert_eq!(active["interests"].as_array().unwrap().len(), 5);
    }
}
