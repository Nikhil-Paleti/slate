//! Links between tasks: `POST /api/links` makes one, `DELETE /api/links/{id}`
//! removes it, and `GET /api/tasks/{id}` lists a task's as `links`.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, post};
use axum::{Json, Router};
use serde_json::{Value, json};

use super::{Fields, create, not_found, remove, tasks};
use crate::auth::Caller;
use crate::engine::Engine;
use crate::error::{ApiError, ApiResult};
use crate::links;
use crate::model::Entity;

pub fn routes() -> Router<Engine> {
    Router::new()
        .route("/api/links", post(add))
        .route("/api/links/{id}", delete(drop))
}

fn task_arg(body: &Fields, name: &str) -> ApiResult<String> {
    body.get(name)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| ApiError::BadRequest(format!("{name} is required: a task id or WRK-12")))
}

/// `POST /api/links` with `from` and `to` (ids or WRK-12) and `kind`
/// (`blocks`, `relates` or `source`). The same link made twice is one link:
/// the second answers 200 with the first.
async fn add(
    State(engine): State<Engine>,
    caller: Caller,
    Json(body): Json<Fields>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let from = tasks::resolve(&engine, task_arg(&body, "from")?).await?;
    let to = tasks::resolve(&engine, task_arg(&body, "to")?).await?;
    let kind = body.get("kind").cloned().ok_or_else(|| {
        ApiError::BadRequest("kind is required: blocks, relates or source".into())
    })?;
    let found = {
        let (from, to, kind) = (from.clone(), to.clone(), kind.clone());
        engine
            .db
            .call(move |c| {
                Ok(links::existing(
                    c,
                    &from,
                    &to,
                    kind.as_str().unwrap_or_default(),
                )?)
            })
            .await?
    };
    let (status, id) = match found {
        Some(id) => (StatusCode::OK, id),
        None => {
            let mut fields = Fields::new();
            if let Some(id) = body.get("id") {
                fields.insert("id".into(), id.clone());
            }
            fields.insert("from_id".into(), json!(from));
            fields.insert("to_id".into(), json!(to));
            fields.insert("kind".into(), kind);
            let id = create(
                &engine,
                caller.author(),
                Entity::Link,
                fields,
                &[("deleted", json!(false))],
                &[],
            )
            .await?;
            (StatusCode::CREATED, id)
        }
    };
    let link = engine
        .db
        .call(move |c| Ok(links::read(c, &id)?))
        .await?
        .ok_or_else(|| not_found(Entity::Link))?;
    Ok((status, Json(link)))
}

/// `DELETE /api/links/{id}`.
async fn drop(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    remove(&engine, caller.author(), Entity::Link, id).await?;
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
        for (id, title, kind) in [
            ("sand", "Sand the doors", "task"),
            ("paint", "Paint the doors", "task"),
        ] {
            let (status, out) = app
                .post(
                    "/api/tasks",
                    json!({"id": id, "space_id": "p", "title": title, "kind": kind}),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{out}");
        }
        app
    }

    #[tokio::test]
    async fn make_list_and_remove() {
        let app = setup().await;
        let (status, link) = app
            .post(
                "/api/links",
                json!({"from": "PER-1", "to": "paint", "kind": "blocks"}),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{link}");
        assert_eq!(
            (link["from_id"].as_str(), link["to_id"].as_str()),
            (Some("sand"), Some("paint"))
        );

        // The same link again is the same link.
        let (status, again) = app
            .post(
                "/api/links",
                json!({"from": "sand", "to": "PER-2", "kind": "blocks"}),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(again["id"], link["id"]);

        let (_, sand) = app.get("/api/tasks/PER-1").await;
        assert_eq!(sand["links"][0]["role"], "blocks");
        assert_eq!(sand["links"][0]["task"]["identifier"], "PER-2");
        let (_, paint) = app.get("/api/tasks/PER-2").await;
        assert_eq!(paint["links"][0]["role"], "blocked_by");
        assert_eq!(paint["links"][0]["task"]["title"], "Sand the doors");

        let path = format!("/api/links/{}", link["id"].as_str().unwrap());
        let (status, _) = app.request(Method::DELETE, &path, None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (_, paint) = app.get("/api/tasks/PER-2").await;
        assert_eq!(paint["links"], json!([]));
    }

    #[tokio::test]
    async fn relates_either_way_is_one_link() {
        let app = setup().await;
        let (_, one) = app
            .post(
                "/api/links",
                json!({"from": "sand", "to": "paint", "kind": "relates"}),
            )
            .await;
        let (status, two) = app
            .post(
                "/api/links",
                json!({"from": "paint", "to": "sand", "kind": "relates"}),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(one["id"], two["id"]);
    }

    #[tokio::test]
    async fn turns_away_bad_links() {
        let app = setup().await;
        let (status, _) = app
            .post(
                "/api/links",
                json!({"from": "sand", "to": "sand", "kind": "relates"}),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        let (status, _) = app
            .post(
                "/api/links",
                json!({"from": "sand", "to": "paint", "kind": "parent"}),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        let (status, _) = app
            .post(
                "/api/links",
                json!({"from": "sand", "to": "PER-99", "kind": "blocks"}),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _) = app
            .post("/api/links", json!({"from": "sand", "kind": "blocks"}))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn a_deleted_task_drops_out_of_links() {
        let app = setup().await;
        app.post(
            "/api/links",
            json!({"from": "sand", "to": "paint", "kind": "blocks"}),
        )
        .await;
        app.request(Method::DELETE, "/api/tasks/paint", None).await;
        let (_, sand) = app.get("/api/tasks/sand").await;
        assert_eq!(sand["links"], json!([]));
    }
}
