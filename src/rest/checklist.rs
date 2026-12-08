//! Checklist items on tasks. They're added through their task
//! (`POST /api/tasks/{id or WRK-12}/checklist`) and changed by their own id;
//! `GET /api/tasks/{id}` lists them as `checklist_items`.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{patch, post};
use axum::{Json, Router};
use serde_json::{Value, json};

use super::{Fields, create, not_found, remove, tasks, update};
use crate::auth::Caller;
use crate::checklist;
use crate::engine::Engine;
use crate::error::ApiResult;
use crate::model::Entity;

pub fn routes() -> Router<Engine> {
    Router::new()
        .route("/api/tasks/{id}/checklist", post(add))
        .route("/api/checklist/{id}", patch(edit).delete(delete))
}

async fn fetch(engine: &Engine, id: String) -> ApiResult<Json<Value>> {
    engine
        .db
        .call(move |c| Ok(checklist::read(c, &id)?))
        .await?
        .map(Json)
        .ok_or_else(|| not_found(Entity::CheckItem))
}

/// `POST /api/tasks/{id or WRK-12}/checklist` with `text`, and optionally
/// `done` and `position`. Goes at the end unless a position is given.
async fn add(
    State(engine): State<Engine>,
    caller: Caller,
    Path(task): Path<String>,
    Json(mut body): Json<Fields>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let task = tasks::resolve(&engine, task).await?;
    let at_end = {
        let task = task.clone();
        engine
            .db
            .call(move |c| Ok(checklist::next_position(c, &task)?))
            .await?
    };
    body.insert("task_id".into(), json!(task));
    let defaults = [
        ("done", json!(false)),
        ("position", json!(at_end)),
        ("deleted", json!(false)),
    ];
    let id = create(
        &engine,
        caller.author(),
        Entity::CheckItem,
        body,
        &defaults,
        &["text"],
    )
    .await?;
    Ok((StatusCode::CREATED, fetch(&engine, id).await?))
}

/// `PATCH /api/checklist/{id}` with `text`, `done` or `position`.
async fn edit(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
    Json(body): Json<Fields>,
) -> ApiResult<Json<Value>> {
    update(
        &engine,
        caller.author(),
        Entity::CheckItem,
        id.clone(),
        body,
    )
    .await?;
    fetch(&engine, id).await
}

/// `DELETE /api/checklist/{id}`.
async fn delete(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    remove(&engine, caller.author(), Entity::CheckItem, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use crate::testutil::TestApp;
    use axum::http::{Method, StatusCode};
    use serde_json::json;

    async fn setup() -> TestApp {
        let app = TestApp::new().await;
        app.post(
            "/api/spaces",
            json!({"id": "p", "name": "Personal", "key": "PER"}),
        )
        .await;
        let (status, _) = app
            .post(
                "/api/tasks",
                json!({"id": "shop", "space_id": "p", "title": "Groceries"}),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
        app
    }

    #[tokio::test]
    async fn add_tick_reorder_delete() {
        let app = setup().await;
        let (status, eggs) = app
            .post("/api/tasks/PER-1/checklist", json!({"text": "Eggs"}))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{eggs}");
        assert_eq!(eggs["task_id"], "shop");
        assert_eq!(eggs["done"], false);
        let (_, milk) = app
            .post("/api/tasks/shop/checklist", json!({"text": "Milk"}))
            .await;
        let (_, bread) = app
            .post(
                "/api/tasks/shop/checklist",
                json!({"id": "bread", "text": "Bread", "done": true}),
            )
            .await;
        assert_eq!(bread["id"], "bread");
        assert!(eggs["position"].as_str() < milk["position"].as_str());
        assert!(milk["position"].as_str() < bread["position"].as_str());

        let (_, task) = app.get("/api/tasks/PER-1").await;
        assert_eq!(task["checklist"], json!({"total": 3, "done": 1}));
        let texts: Vec<_> = task["checklist_items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["text"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(texts, ["Eggs", "Milk", "Bread"]);

        let milk_url = format!("/api/checklist/{}", milk["id"].as_str().unwrap());
        let (status, milk) = app
            .request(
                Method::PATCH,
                &milk_url,
                Some(json!({"done": true, "position": "0i"})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{milk}");
        assert_eq!(milk["done"], true);

        let (status, _) = app
            .request(Method::DELETE, "/api/checklist/bread", None)
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, _) = app
            .request(
                Method::PATCH,
                "/api/checklist/nope",
                Some(json!({"done": true})),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        let (_, task) = app.get("/api/tasks/shop").await;
        assert_eq!(task["checklist"], json!({"total": 2, "done": 1}));
        assert_eq!(task["checklist_items"][0]["text"], "Milk");
        let (_, list) = app.get("/api/tasks").await;
        assert_eq!(
            list["tasks"][0]["checklist"],
            json!({"total": 2, "done": 1})
        );
        assert!(
            list["tasks"][0].get("checklist_items").is_none(),
            "lists stay short"
        );
    }

    #[tokio::test]
    async fn needs_text_and_an_task() {
        let app = setup().await;
        let (status, _) = app.post("/api/tasks/shop/checklist", json!({})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, _) = app
            .post("/api/tasks/PER-9/checklist", json!({"text": "x"}))
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, body) = app
            .post("/api/tasks/shop/checklist", json!({"text": 5}))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "invalid_value");
    }
}
