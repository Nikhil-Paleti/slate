//! `/api/interests`: things he keeps coming back to, with their spaces,
//! next step and time. At most four are active at once; making a fifth
//! active answers 409 and names the ones to park.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Fields, create, not_found, remove, update};
use crate::auth::Caller;
use crate::engine::Engine;
use crate::error::{ApiError, ApiResult};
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

/// Turns down a write that would make a fifth interest active.
async fn check_cap(engine: &Engine, id: &str, body: &Fields) -> ApiResult<()> {
    if body.get("state").and_then(Value::as_str) != Some("active") {
        return Ok(());
    }
    let id = id.to_owned();
    let full = engine
        .db
        .call(move |c| Ok(interests::over_cap(c, &id)?))
        .await?;
    match full {
        Some(names) => Err(ApiError::Conflict(interests::cap_message(&names))),
        None => Ok(()),
    }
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
    let given = body.get("id").and_then(Value::as_str).unwrap_or("");
    check_cap(&engine, given, &body).await?;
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
    check_cap(&engine, &id, &body).await?;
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

        let (_, rl) = app.get("/api/interests/rl").await;
        assert_eq!(rl["spaces"], json!(["PER", "WRK"]));
        assert_eq!(
            rl["counts"],
            json!({"open_tasks": 1, "done_tasks": 1, "projects": 1, "habits": 1})
        );
        assert_eq!(rl["next_task"]["id"], "a");
        assert_eq!(rl["next_task"]["identifier"], "WRK-1");
        assert!(rl["last_active_at"].is_i64(), "the done task counts: {rl}");

        // A task set to another interest still follows its project's.
        made(
            &app,
            "/api/interests",
            json!({"id": "k", "name": "Kernels"}),
        )
        .await;
        let (status, _) = app
            .request(
                Method::PATCH,
                "/api/tasks/a",
                Some(json!({"interest_id": "k"})),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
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
    async fn four_can_be_active_at_once() {
        let app = TestApp::new().await;
        for id in ["a", "b", "c", "d"] {
            made(
                &app,
                "/api/interests",
                json!({"id": id, "name": id.to_uppercase(), "state": "active"}),
            )
            .await;
        }
        let (status, body) = app
            .post(
                "/api/interests",
                json!({"id": "e", "name": "E", "state": "active"}),
            )
            .await;
        assert_eq!(status, StatusCode::CONFLICT);
        let msg = body["error"]["message"].as_str().unwrap();
        assert!(msg.contains("A, B, C, D"), "{msg}");

        made(&app, "/api/interests", json!({"id": "e", "name": "E"})).await;
        let (status, _) = app
            .request(
                Method::PATCH,
                "/api/interests/e",
                Some(json!({"state": "active"})),
            )
            .await;
        assert_eq!(status, StatusCode::CONFLICT);
        // An active one saving itself as active again is fine.
        let (status, _) = app
            .request(
                Method::PATCH,
                "/api/interests/a",
                Some(json!({"state": "active", "why": "fun"})),
            )
            .await;
        assert_eq!(status, StatusCode::OK);

        // Parking one makes room; archived and deleted ones don't count.
        let (status, _) = app
            .request(
                Method::PATCH,
                "/api/interests/a",
                Some(json!({"state": "archived"})),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        let (status, _) = app.request(Method::DELETE, "/api/interests/b", None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, e) = app
            .request(
                Method::PATCH,
                "/api/interests/e",
                Some(json!({"state": "active"})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{e}");

        let (_, list) = app.get("/api/interests").await;
        let names: Vec<&str> = list["interests"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["C", "D", "E", "A"], "active first, then archived");
        let (_, active) = app.get("/api/interests?state=active").await;
        assert_eq!(active["interests"].as_array().unwrap().len(), 3);
    }
}
