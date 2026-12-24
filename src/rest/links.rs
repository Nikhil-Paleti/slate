//! Links between tasks: `POST /api/v2/links` makes one, `DELETE /api/v2/links/{id}`
//! removes it, and `GET /api/v2/tasks/{id}` lists a task's as `links`.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, post};
use axum::{Json, Router};
use serde_json::Value;

use super::{Fields, not_found, tasks};
use crate::auth::Caller;
use crate::engine::Engine;
use crate::error::{ApiError, ApiResult};
use crate::links;
use crate::model::Entity;

pub fn routes() -> Router<Engine> {
    Router::new()
        .route("/api/v2/links", post(add))
        .route("/api/v2/links/{id}", delete(drop))
}

fn task_arg(body: &Fields, name: &str) -> ApiResult<String> {
    body.get(name)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| ApiError::BadRequest(format!("{name} is required: a task's id")))
}

/// `POST /api/v2/links` with `from` and `to` (ids) and `kind`
/// (`blocks` or `relates`). It takes the place of how the two were connected;
/// when they already were this way it answers 200 with that link.
async fn add(
    State(engine): State<Engine>,
    caller: Caller,
    Json(body): Json<Fields>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let from = tasks::resolve(&engine, task_arg(&body, "from")?).await?;
    let to = tasks::resolve(&engine, task_arg(&body, "to")?).await?;
    let kind = body
        .get("kind")
        .cloned()
        .ok_or_else(|| ApiError::BadRequest("kind is required: blocks or relates".into()))?;
    let kind = kind
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| ApiError::BadRequest("kind is blocks or relates".into()))?;
    let (made, id) = engine
        .write(caller.author(), move |w| {
            let had = links::existing(w.tx(), &from, &to, &kind)?;
            let id = links::save_in(w, &from, &to, &kind)?;
            Ok((had.is_none(), id))
        })
        .await?;
    let status = if made {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    let link = engine
        .db
        .call(move |c| Ok(links::read(c, &id)?))
        .await?
        .ok_or_else(|| not_found(Entity::Link))?;
    Ok((status, Json(link)))
}

/// `DELETE /api/v2/links/{id}`: its two tasks aren't connected any more.
async fn drop(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    engine
        .write(caller.author(), move |w| {
            let link = links::read(w.tx(), &id)?.ok_or_else(|| not_found(Entity::Link))?;
            let end = |f: &str| link[f].as_str().unwrap_or_default();
            links::remove_in(w, end("from_id"), end("to_id"), None)?;
            Ok(())
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use crate::testutil::TestApp;
    use axum::http::{Method, StatusCode};
    use serde_json::json;

    async fn setup() -> TestApp {
        let app = TestApp::new().await;
        app.post("/api/v2/spaces", json!({"id": "p", "name": "Personal"}))
            .await;
        for (id, title) in [("sand", "Sand the doors"), ("paint", "Paint the doors")] {
            let (status, out) = app
                .post("/api/v2/tasks", json!({"id": id, "title": title}))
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
                "/api/v2/links",
                json!({"from": "00000001", "to": "paint", "kind": "blocks"}),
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
                "/api/v2/links",
                json!({"from": "sand", "to": "00000002", "kind": "blocks"}),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(again["id"], link["id"]);

        let (_, sand) = app.get("/api/v2/tasks/00000001").await;
        assert_eq!(sand["links"][0]["role"], "blocks");
        assert_eq!(sand["links"][0]["task"]["short_id"], "00000002");
        let (_, paint) = app.get("/api/v2/tasks/00000002").await;
        assert_eq!(paint["links"][0]["role"], "blocked_by");
        assert_eq!(paint["links"][0]["task"]["title"], "Sand the doors");

        let path = format!("/api/v2/links/{}", link["id"].as_str().unwrap());
        let (status, _) = app.request(Method::DELETE, &path, None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (_, paint) = app.get("/api/v2/tasks/00000002").await;
        assert_eq!(paint["links"], json!([]));

        // Made again, it's the same row back.
        let (status, back) = app
            .post(
                "/api/v2/links",
                json!({"from": "sand", "to": "paint", "kind": "blocks"}),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(back["id"], link["id"]);
        assert_eq!(link["id"], crate::links::link_id("sand", "paint", "blocks"));
    }

    #[tokio::test]
    async fn relates_either_way_is_one_link() {
        let app = setup().await;
        let (_, one) = app
            .post(
                "/api/v2/links",
                json!({"from": "sand", "to": "paint", "kind": "relates"}),
            )
            .await;
        let (status, two) = app
            .post(
                "/api/v2/links",
                json!({"from": "paint", "to": "sand", "kind": "relates"}),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(one["id"], two["id"]);
    }

    #[tokio::test]
    async fn two_tasks_have_one_connection() {
        let app = setup().await;
        let shown = async || {
            let (_, sand) = app.get("/api/v2/tasks/sand").await;
            let links = sand["links"].as_array().unwrap().clone();
            links
                .iter()
                .map(|l| l["role"].as_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        };
        for (from, to, kind, want) in [
            ("sand", "paint", "relates", "relates"),
            ("paint", "sand", "blocks", "blocked_by"),
            ("sand", "paint", "blocks", "blocks"),
            // From before: it means related.
            ("sand", "paint", "source", "relates"),
        ] {
            let body = json!({"from": from, "to": to, "kind": kind});
            let (status, out) = app.post("/api/v2/links", body).await;
            assert_eq!(status, StatusCode::CREATED, "{out}");
            assert_eq!(shown().await, [want]);
        }

        // Two devices that were apart, and an older app, each made one.
        let link = |id: &str, kind: &str, n: u64| {
            let set = |f: &str, v: &str| json!({"entity": "link", "id": id, "field": f, "value": v, "hlc": crate::testutil::hlc_at(n, "mac")});
            vec![
                set("from_id", "sand"),
                set("to_id", "paint"),
                set("kind", kind),
            ]
        };
        let changes = [link("l1", "source", 1), link("l2", "blocks", 2)].concat();
        let push = json!({"client_id": "mac", "changes": changes});
        let (_, out) = app.post("/api/v2/sync/push", push).await;
        assert_eq!(out["results"][5]["result"], "accepted", "{out}");
        assert_eq!(shown().await, ["blocks"], "blocking wins");
        let (status, _) = app.request(Method::DELETE, "/api/v2/links/l2", None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert_eq!(shown().await, [""; 0], "every link between them is gone");
        let (status, _) = app.request(Method::DELETE, "/api/v2/links/l2", None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn turns_away_bad_links() {
        let app = setup().await;
        let (status, _) = app
            .post(
                "/api/v2/links",
                json!({"from": "sand", "to": "sand", "kind": "relates"}),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        let (status, _) = app
            .post(
                "/api/v2/links",
                json!({"from": "sand", "to": "paint", "kind": "parent"}),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        let (status, _) = app
            .post(
                "/api/v2/links",
                json!({"from": "sand", "to": "PER-99", "kind": "blocks"}),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _) = app
            .post("/api/v2/links", json!({"from": "sand", "kind": "blocks"}))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn a_deleted_task_drops_out_of_links() {
        let app = setup().await;
        app.post(
            "/api/v2/links",
            json!({"from": "sand", "to": "paint", "kind": "blocks"}),
        )
        .await;
        app.request(Method::DELETE, "/api/v2/tasks/paint", None)
            .await;
        let (_, sand) = app.get("/api/v2/tasks/sand").await;
        assert_eq!(sand["links"], json!([]));
    }
}
