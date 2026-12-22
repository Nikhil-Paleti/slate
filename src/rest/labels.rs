//! `/api/labels`: labels in one space, or shared by all (`space_id` null).

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use rusqlite::{Connection, OptionalExtension, Row};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Fields, create, not_found, remove, update};
use crate::auth::Caller;
use crate::engine::Engine;
use crate::error::ApiResult;
use crate::model::Entity;

pub fn routes() -> Router<Engine> {
    Router::new()
        .route("/api/labels", get(list).post(post))
        .route("/api/labels/{id}", get(one).patch(patch).delete(delete))
}

const COLUMNS: &str = "id, space_id, name, color, created_at, updated_at";

/// A row of [`COLUMNS`], read by column name.
fn to_json(r: &Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": r.get::<_, String>("id")?,
        "space_id": r.get::<_, Option<String>>(1)?,
        "name": r.get::<_, String>("name")?,
        "color": r.get::<_, String>("color")?,
        "created_at": r.get::<_, i64>("created_at")?,
        "updated_at": r.get::<_, i64>("updated_at")?,
    }))
}

fn read(c: &Connection, id: &str) -> rusqlite::Result<Option<Value>> {
    c.query_row(
        &format!("SELECT {COLUMNS} FROM labels WHERE id = ?1 AND deleted = 0"),
        [id],
        to_json,
    )
    .optional()
}

async fn fetch(engine: &Engine, id: String) -> ApiResult<Json<Value>> {
    engine
        .db
        .call(move |c| Ok(read(c, &id)?))
        .await?
        .map(Json)
        .ok_or_else(|| not_found(Entity::Label))
}

#[derive(Debug, Deserialize)]
struct ListQuery {
    /// Only labels usable in this space: its own plus shared ones.
    space: Option<String>,
}

/// `GET /api/labels[?space=ID]`, by name.
async fn list(State(engine): State<Engine>, Query(q): Query<ListQuery>) -> ApiResult<Json<Value>> {
    let labels = engine
        .db
        .call(move |c| {
            let mut stmt = c.prepare_cached(&format!(
                "SELECT {COLUMNS} FROM labels
                 WHERE deleted = 0 AND (?1 IS NULL OR space_id IS NULL OR space_id = ?1)
                 ORDER BY name COLLATE NOCASE"
            ))?;
            let rows = stmt
                .query_map([q.space], to_json)?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
        .await?;
    Ok(Json(json!({ "labels": labels })))
}

async fn one(State(engine): State<Engine>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    fetch(&engine, id).await
}

/// `POST /api/labels` with `name`, optional `color` and `space_id`.
async fn post(
    State(engine): State<Engine>,
    caller: Caller,
    Json(body): Json<Fields>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let color =
        crate::defaults::label_color(body.get("name").and_then(Value::as_str).unwrap_or(""));
    let defaults = [
        ("space_id", Value::Null),
        ("color", json!(color)),
        ("deleted", json!(false)),
    ];
    let id = create(
        &engine,
        caller.author(),
        Entity::Label,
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
    update(&engine, caller.author(), Entity::Label, id.clone(), body).await?;
    fetch(&engine, id).await
}

async fn delete(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    remove(&engine, caller.author(), Entity::Label, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use crate::testutil::TestApp;
    use axum::http::{Method, StatusCode};
    use serde_json::json;

    #[tokio::test]
    async fn labels_per_space_and_shared() {
        let app = TestApp::new().await;
        app.post(
            "/api/spaces",
            json!({"id": "w", "name": "Work", "key": "WRK"}),
        )
        .await;
        app.post(
            "/api/spaces",
            json!({"id": "p", "name": "Personal", "key": "PER"}),
        )
        .await;
        let (status, bug) = app
            .post(
                "/api/labels",
                json!({"name": "bug", "space_id": "w", "color": "#ff3b30"}),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(bug["color"], "#ff3b30");
        app.post("/api/labels", json!({"name": "errand", "space_id": "p"}))
            .await;
        let (_, urgent) = app.post("/api/labels", json!({"name": "Waiting"})).await;
        assert_eq!(urgent["space_id"], json!(null));
        assert_eq!(
            urgent["color"], "#30a46c",
            "as the web app colours \"Waiting\""
        );

        let names = |v: &serde_json::Value| -> Vec<String> {
            v["labels"]
                .as_array()
                .unwrap()
                .iter()
                .map(|l| l["name"].as_str().unwrap().to_owned())
                .collect()
        };
        let (_, work) = app.get("/api/labels?space=w").await;
        assert_eq!(names(&work), ["bug", "Waiting"]);
        let (_, all) = app.get("/api/labels").await;
        assert_eq!(names(&all), ["bug", "errand", "Waiting"]);

        let id = bug["id"].as_str().unwrap();
        app.request(Method::DELETE, &format!("/api/labels/{id}"), None)
            .await;
        let (_, work) = app.get("/api/labels?space=w").await;
        assert_eq!(names(&work), ["Waiting"]);
    }

    #[tokio::test]
    async fn label_space_must_exist() {
        let app = TestApp::new().await;
        let (status, body) = app
            .post("/api/labels", json!({"name": "bug", "space_id": "nope"}))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "missing_reference");
    }
}
