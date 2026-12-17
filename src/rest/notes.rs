//! Notes on projects and interests. They're added through their parent
//! (`POST /api/projects/{id}/notes`, `POST /api/interests/{id}/notes`) and
//! changed by their own id; `GET` on the parent lists them as `notes`.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{patch, post};
use axum::{Json, Router};
use serde_json::{Value, json};

use super::{Fields, create, not_found, remove, update};
use crate::auth::Caller;
use crate::engine::Engine;
use crate::error::{ApiError, ApiResult};
use crate::model::Entity;
use crate::notes::{self, Parent};

pub fn routes() -> Router<Engine> {
    Router::new()
        .route("/api/projects/{id}/notes", post(add_to_project))
        .route("/api/interests/{id}/notes", post(add_to_interest))
        .route("/api/notes/{id}", patch(edit).delete(delete))
}

async fn fetch(engine: &Engine, id: String) -> ApiResult<Json<Value>> {
    engine
        .db
        .call(move |c| Ok(notes::read(c, &id)?))
        .await?
        .map(Json)
        .ok_or_else(|| not_found(Entity::Note))
}

/// `POST /api/projects/{id}/notes` with `text`, and optionally `url`,
/// `done`, `pinned` and `position`. Goes at the end unless a position is
/// given.
async fn add_to_project(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
    Json(body): Json<Fields>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    add(engine, caller, Parent::Project, id, body).await
}

/// `POST /api/interests/{id}/notes`, as for a project.
async fn add_to_interest(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
    Json(body): Json<Fields>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    add(engine, caller, Parent::Interest, id, body).await
}

async fn add(
    engine: Engine,
    caller: Caller,
    parent: Parent,
    id: String,
    mut body: Fields,
) -> ApiResult<(StatusCode, Json<Value>)> {
    if body.contains_key("project_id") || body.contains_key("interest_id") {
        return Err(ApiError::BadRequest(
            "a note's project or interest comes from the address".into(),
        ));
    }
    let (live, at_end) = {
        let id = id.clone();
        engine
            .db
            .call(move |c| {
                let live = match parent {
                    Parent::Project => super::projects::read(c, &id)?.is_some(),
                    Parent::Interest => crate::interests::read(c, &id)?.is_some(),
                };
                Ok((live, notes::next_position(c, parent, &id)?))
            })
            .await?
    };
    if !live {
        return Err(not_found(match parent {
            Parent::Project => Entity::Project,
            Parent::Interest => Entity::Interest,
        }));
    }
    body.insert(parent.column().into(), json!(id));
    let defaults = [
        ("url", json!("")),
        ("done", json!(false)),
        ("pinned", json!(false)),
        ("position", json!(at_end)),
        ("deleted", json!(false)),
    ];
    let id = create(
        &engine,
        caller.author(),
        Entity::Note,
        body,
        &defaults,
        &["text"],
    )
    .await?;
    Ok((StatusCode::CREATED, fetch(&engine, id).await?))
}

/// `PATCH /api/notes/{id}` with `text`, `url`, `done`, `pinned` or
/// `position`.
async fn edit(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
    Json(body): Json<Fields>,
) -> ApiResult<Json<Value>> {
    update(&engine, caller.author(), Entity::Note, id.clone(), body).await?;
    fetch(&engine, id).await
}

/// `DELETE /api/notes/{id}`.
async fn delete(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    remove(&engine, caller.author(), Entity::Note, id).await?;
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
                "/api/projects",
                json!({"id": "house", "space_id": "p", "name": "House"}),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
        let (status, _) = app
            .post("/api/interests", json!({"id": "rl", "name": "RL"}))
            .await;
        assert_eq!(status, StatusCode::CREATED);
        app
    }

    #[tokio::test]
    async fn add_pin_tick_delete() {
        let app = setup().await;
        let (status, plan) = app
            .post(
                "/api/projects/house/notes",
                json!({"text": "Floor plan", "url": "https://example.com/plan"}),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{plan}");
        assert_eq!(plan["project_id"], "house");
        assert_eq!(plan["interest_id"], json!(null));
        assert_eq!(plan["pinned"], false);
        let (_, paint) = app
            .post("/api/projects/house/notes", json!({"text": "Pick paint"}))
            .await;
        assert_eq!(paint["url"], "");
        assert!(plan["position"].as_str() < paint["position"].as_str());

        let paint_url = format!("/api/notes/{}", paint["id"].as_str().unwrap());
        let (status, paint) = app
            .request(Method::PATCH, &paint_url, Some(json!({"pinned": true})))
            .await;
        assert_eq!(status, StatusCode::OK, "{paint}");

        let (_, house) = app.get("/api/projects/house").await;
        let texts: Vec<_> = house["notes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["text"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(texts, ["Pick paint", "Floor plan"]);
        let (_, list) = app.get("/api/projects").await;
        assert!(
            list["projects"][0].get("notes").is_none(),
            "lists stay short"
        );

        let (status, _) = app.request(Method::DELETE, &paint_url, None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, _) = app
            .request(Method::PATCH, &paint_url, Some(json!({"done": true})))
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (_, house) = app.get("/api/projects/house").await;
        assert_eq!(house["notes"].as_array().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn interests_have_notes_too() {
        let app = setup().await;
        let (status, note) = app
            .post("/api/interests/rl/notes", json!({"text": "Read Sutton"}))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{note}");
        assert_eq!(note["interest_id"], "rl");
        let (_, rl) = app.get("/api/interests/rl").await;
        assert_eq!(rl["notes"][0]["text"], "Read Sutton");

        let url = format!("/api/notes/{}", note["id"].as_str().unwrap());
        let (status, body) = app
            .request(Method::PATCH, &url, Some(json!({"project_id": "house"})))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(body["error"]["code"], "note_parent");
    }

    #[tokio::test]
    async fn needs_text_a_live_parent_and_a_good_link() {
        let app = setup().await;
        let (status, _) = app.post("/api/projects/house/notes", json!({})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, _) = app
            .post("/api/projects/nope/notes", json!({"text": "x"}))
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _) = app
            .post(
                "/api/projects/house/notes",
                json!({"text": "x", "interest_id": "rl"}),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, body) = app
            .post(
                "/api/projects/house/notes",
                json!({"text": "x", "url": "javascript:alert(1)"}),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "invalid_value");

        let (status, _) = app
            .request(Method::DELETE, "/api/projects/house", None)
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, _) = app
            .post("/api/projects/house/notes", json!({"text": "x"}))
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
}
