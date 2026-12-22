//! `/api/spaces`: the spaces he makes, like Work or Garden.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use rusqlite::{Connection, OptionalExtension, Row};
use serde_json::{Value, json};

use super::{Fields, create, not_found, update, update_in};
use crate::auth::Caller;
use crate::engine::Engine;
use crate::error::ApiResult;
use crate::model::Entity;

pub fn routes() -> Router<Engine> {
    Router::new()
        .route("/api/spaces", get(list).post(post))
        .route("/api/spaces/{id}", get(one).patch(patch).delete(delete))
        .route("/api/spaces/{id}/week", get(week))
}

const COLUMNS: &str = "id, name, key, position, created_at, updated_at, weekly_min, day_min";

/// A row of [`COLUMNS`], read by column name.
fn to_json(r: &Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": r.get::<_, String>("id")?,
        "name": r.get::<_, String>("name")?,
        "key": r.get::<_, String>("key")?,
        "position": r.get::<_, String>("position")?,
        "created_at": r.get::<_, i64>("created_at")?,
        "updated_at": r.get::<_, i64>("updated_at")?,
        "weekly_min": r.get::<_, Option<i64>>(6)?,
        "day_min": r.get::<_, Option<i64>>(7)?,
    }))
}

fn read(c: &Connection, id: &str) -> rusqlite::Result<Option<Value>> {
    c.query_row(
        &format!("SELECT {COLUMNS} FROM spaces WHERE id = ?1 AND deleted = 0"),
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
        .ok_or_else(|| not_found(Entity::Space))
}

/// `GET /api/spaces`, in position order.
async fn list(State(engine): State<Engine>) -> ApiResult<Json<Value>> {
    let spaces = engine
        .db
        .call(|c| {
            let mut stmt = c.prepare_cached(&format!(
                "SELECT {COLUMNS} FROM spaces WHERE deleted = 0 ORDER BY position, created_at"
            ))?;
            let rows = stmt
                .query_map([], to_json)?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
        .await?;
    Ok(Json(json!({ "spaces": spaces })))
}

#[derive(Debug, serde::Deserialize)]
struct WeekQuery {
    today: Option<String>,
}

/// `GET /api/spaces/{id}/week?today=`: the week's hours, planned and
/// tracked time (see [`crate::capacity`]).
async fn week(
    State(engine): State<Engine>,
    Path(id): Path<String>,
    Query(q): Query<WeekQuery>,
) -> ApiResult<Json<Value>> {
    let today = match q.today.as_deref() {
        None => crate::habits::server_today(),
        Some(s) => crate::habits::parse_date(s).ok_or_else(|| {
            crate::error::ApiError::BadRequest("today must be a YYYY-MM-DD date".into())
        })?,
    };
    let _ = fetch(&engine, id.clone()).await?;
    let out = engine
        .db
        .call(move |c| crate::capacity::week(c, &id, today))
        .await?;
    Ok(Json(out))
}

async fn one(State(engine): State<Engine>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    fetch(&engine, id).await
}

/// `POST /api/spaces` with `name` and `key` (e.g. "WRK").
async fn post(
    State(engine): State<Engine>,
    caller: Caller,
    Json(body): Json<Fields>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let defaults = [
        ("position", json!("")),
        ("weekly_min", Value::Null),
        ("day_min", Value::Null),
        ("deleted", json!(false)),
    ];
    let id = create(
        &engine,
        caller.author(),
        Entity::Space,
        body,
        &defaults,
        &["name", "key"],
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

/// Deletes a space with its tasks, projects, habits and labels, as the
/// web app does, so nothing is left behind in a space no one can see.
async fn delete(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    engine
        .write(caller.author(), move |w| delete_in(w, &id).map(|_| ()))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// [`delete`] inside an open write: how many tasks went with the space.
/// Deleting a deleted space again does nothing.
pub fn delete_in(w: &mut crate::engine::LocalWriter<'_>, id: &str) -> anyhow::Result<usize> {
    let deleted: Option<bool> = w
        .tx()
        .query_row("SELECT deleted FROM spaces WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .optional()?;
    match deleted {
        None => return Err(not_found(Entity::Space).into()),
        Some(true) => return Ok(0),
        Some(false) => {}
    }
    let gone = |table: &str| -> rusqlite::Result<Vec<String>> {
        w.tx()
            .prepare(&format!(
                "SELECT id FROM {table} WHERE space_id = ?1 AND deleted = 0"
            ))?
            .query_map([id], |r| r.get(0))?
            .collect()
    };
    let mut rows = Vec::new();
    let mut tasks = 0;
    for (table, entity) in [
        ("tasks", Entity::Task),
        ("projects", Entity::Project),
        ("habits", Entity::Habit),
        ("labels", Entity::Label),
    ] {
        let ids = gone(table)?;
        if entity == Entity::Task {
            tasks = ids.len();
        }
        rows.extend(ids.into_iter().map(|r| (entity, r)));
    }
    let deleted = || {
        let mut f = Fields::new();
        f.insert("deleted".into(), Value::Bool(true));
        f
    };
    update_in(w, Entity::Space, id, deleted())?;
    for (entity, row) in rows {
        update_in(w, entity, &row, deleted())?;
    }
    Ok(tasks)
}

#[cfg(test)]
mod tests {
    use crate::testutil::TestApp;
    use axum::http::{Method, StatusCode};
    use serde_json::json;

    #[tokio::test]
    async fn deleting_a_space_takes_its_tasks_projects_and_labels() {
        let app = TestApp::new().await;
        for (path, body) in [
            (
                "/api/spaces",
                json!({"id": "g", "name": "Garden", "key": "GAR"}),
            ),
            (
                "/api/spaces",
                json!({"id": "p", "name": "Personal", "key": "PER"}),
            ),
            (
                "/api/interests",
                json!({"id": "outside", "name": "Outside"}),
            ),
            (
                "/api/projects",
                json!({"id": "beds", "space_id": "g", "name": "Beds", "areas": ["outside"]}),
            ),
            (
                "/api/labels",
                json!({"id": "soil", "space_id": "g", "name": "soil"}),
            ),
            (
                "/api/tasks",
                json!({"id": "t", "space_id": "g", "title": "Dig", "project_id": "beds"}),
            ),
            (
                "/api/tasks",
                json!({"id": "k", "space_id": "g", "title": "Edge", "parent_id": "t"}),
            ),
            (
                "/api/tasks",
                json!({"id": "o", "space_id": "p", "title": "Call mom"}),
            ),
        ] {
            let (status, _) = app.post(path, body).await;
            assert_eq!(status, StatusCode::CREATED, "{path}");
        }
        let (status, _) = app.request(Method::DELETE, "/api/spaces/g", None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        for path in [
            "/api/spaces/g",
            "/api/tasks/t",
            "/api/tasks/k",
            "/api/projects/beds",
        ] {
            let (status, _) = app.get(path).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
        }
        let (status, _) = app.get("/api/tasks/o").await;
        assert_eq!(status, StatusCode::OK, "other spaces keep theirs");
        let (status, _) = app.request(Method::DELETE, "/api/spaces/g", None).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "deleting it again is fine");
        let (status, _) = app.request(Method::DELETE, "/api/spaces/nope", None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn time_budgets_start_empty_and_can_be_set() {
        let app = TestApp::new().await;
        let (_, work) = app
            .post(
                "/api/spaces",
                json!({"id": "w", "name": "Work", "key": "WRK"}),
            )
            .await;
        assert!(work["weekly_min"].is_null(), "no default hours");
        assert!(work["day_min"].is_null());
        let (status, work) = app
            .request(
                Method::PATCH,
                "/api/spaces/w",
                Some(json!({"weekly_min": 2400, "day_min": 480})),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(work["weekly_min"], 2400);
        assert_eq!(work["day_min"], 480);

        let (_, habit) = app
            .post(
                "/api/habits",
                json!({"id": "h", "space_id": "w", "name": "Build a kernel"}),
            )
            .await;
        assert!(habit["minutes"].is_null());
        let (_, habit) = app
            .request(Method::PATCH, "/api/habits/h", Some(json!({"minutes": 90})))
            .await;
        assert_eq!(habit["minutes"], 90);

        let (_, interest) = app
            .post("/api/interests", json!({"id": "k", "name": "Kernels"}))
            .await;
        assert!(interest["budget"].is_null());
        let (_, interest) = app
            .request(
                Method::PATCH,
                "/api/interests/k",
                Some(json!({"budget": {"w": 360}})),
            )
            .await;
        assert_eq!(interest["budget"], json!({"w": 360}));
        let (status, _) = app
            .request(
                Method::PATCH,
                "/api/interests/k",
                Some(json!({"budget": {"w": "6h"}})),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn create_list_edit_delete() {
        let app = TestApp::new().await;
        let (status, work) = app
            .post(
                "/api/spaces",
                json!({"name": "Work", "key": "WRK", "position": "a"}),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(work["key"], "WRK");
        let id = work["id"].as_str().unwrap().to_owned();
        app.post(
            "/api/spaces",
            json!({"id": "personal", "name": "Personal", "key": "PER", "position": "b"}),
        )
        .await;

        let (_, list) = app.get("/api/spaces").await;
        let names: Vec<_> = list["spaces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["name"].clone())
            .collect();
        assert_eq!(names, [json!("Work"), json!("Personal")]);

        let (status, edited) = app
            .request(
                Method::PATCH,
                &format!("/api/spaces/{id}"),
                Some(json!({"name": "Job"})),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(edited["name"], "Job");

        let (status, _) = app
            .request(Method::DELETE, "/api/spaces/personal", None)
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, _) = app.get("/api/spaces/personal").await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        // The edits went through the change log, so devices see them.
        let (_, pulled) = app.get("/api/sync/pull").await;
        let deleted = pulled["changes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == "personal" && c["field"] == "deleted")
            .unwrap();
        assert_eq!(deleted["value"], true);
    }

    #[tokio::test]
    async fn bad_requests() {
        let app = TestApp::new().await;
        let (status, _) = app.post("/api/spaces", json!({"name": "Work"})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "key is required");

        let (status, body) = app
            .post("/api/spaces", json!({"name": "Work", "key": "work"}))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "invalid_value");
        let (_, list) = app.get("/api/spaces").await;
        assert_eq!(
            list["spaces"],
            json!([]),
            "a rejected create leaves nothing behind"
        );

        app.post(
            "/api/spaces",
            json!({"id": "w", "name": "Work", "key": "WRK"}),
        )
        .await;
        let (status, _) = app
            .post(
                "/api/spaces",
                json!({"id": "w", "name": "Again", "key": "AGN"}),
            )
            .await;
        assert_eq!(status, StatusCode::CONFLICT);

        let (status, _) = app
            .request(
                Method::PATCH,
                "/api/spaces/nope",
                Some(json!({"name": "x"})),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, body) = app
            .request(
                Method::PATCH,
                "/api/spaces/w",
                Some(json!({"color": "#fff000"})),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "unknown_field");
    }
}
