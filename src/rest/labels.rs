//! `/api/v2/labels`: the labels.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use rusqlite::{Connection, OptionalExtension, Row};
use serde_json::{Value, json};

use super::{Fields, create, not_found, remove, update};
use crate::auth::Caller;
use crate::engine::Engine;
use crate::error::ApiResult;
use crate::model::Entity;

pub fn routes() -> Router<Engine> {
    Router::new()
        .route("/api/v2/labels", get(list).post(post))
        .route("/api/v2/labels/{id}", get(one).patch(patch).delete(delete))
}

const COLUMNS: &str = "id, name, color, created_at, updated_at";

/// A row of [`COLUMNS`], read by column name.
fn to_json(r: &Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": r.get::<_, String>("id")?,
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

/// `GET /api/v2/labels`, by name.
async fn list(State(engine): State<Engine>) -> ApiResult<Json<Value>> {
    let labels = engine
        .db
        .call(move |c| {
            let mut stmt = c.prepare_cached(&format!(
                "SELECT {COLUMNS} FROM labels WHERE deleted = 0 ORDER BY name COLLATE NOCASE"
            ))?;
            let rows = stmt
                .query_map([], to_json)?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
        .await?;
    Ok(Json(json!({ "labels": labels })))
}

async fn one(State(engine): State<Engine>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    fetch(&engine, id).await
}

/// `POST /api/v2/labels` with `name` and an optional `color`.
async fn post(
    State(engine): State<Engine>,
    caller: Caller,
    Json(body): Json<Fields>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let color =
        crate::defaults::label_color(body.get("name").and_then(Value::as_str).unwrap_or(""));
    let defaults = [("color", json!(color)), ("deleted", json!(false))];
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
    async fn labels_are_made_listed_and_deleted() {
        let app = TestApp::new().await;
        let (status, bug) = app
            .post("/api/v2/labels", json!({"name": "bug", "color": "#ff3b30"}))
            .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(bug["color"], "#ff3b30");
        app.post("/api/v2/labels", json!({"name": "errand"})).await;
        let (_, urgent) = app.post("/api/v2/labels", json!({"name": "Waiting"})).await;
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
        let (_, all) = app.get("/api/v2/labels").await;
        assert_eq!(names(&all), ["bug", "errand", "Waiting"]);

        let id = bug["id"].as_str().unwrap();
        app.request(Method::DELETE, &format!("/api/v2/labels/{id}"), None)
            .await;
        let (_, left) = app.get("/api/v2/labels").await;
        assert_eq!(names(&left), ["errand", "Waiting"]);
    }
}
