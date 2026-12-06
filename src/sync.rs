//! Sync endpoints for local-first clients.
//!
//! A device keeps its own SQLite copy and an outbox of field changes, each
//! stamped with its hybrid logical clock. It pushes the outbox, then pulls
//! everything the server has after its cursor, and applies both sides with
//! the same last-writer-wins rule, so every device ends up with the same
//! data.

use axum::extract::{Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::auth::Caller;
use crate::engine::{Change, Engine, Outcome};
use crate::error::{ApiError, ApiResult};
use crate::hlc;

/// Most changes accepted in one push.
pub const MAX_PUSH: usize = 1000;

pub fn routes() -> Router<Engine> {
    Router::new()
        .route("/api/sync/push", post(push))
        .route("/api/sync/pull", get(pull))
}

/// Most changes returned by one pull unless the client asks for fewer.
pub const MAX_PULL: i64 = 1000;

#[derive(Debug, Deserialize)]
pub struct PushRequest {
    /// The device's id; every change's hlc must carry it.
    pub client_id: String,
    pub changes: Vec<Change>,
}

#[derive(Debug, Serialize)]
pub struct PushResponse {
    /// One outcome per change, in order. `stale` means a newer value
    /// already won; `rejected` changes should be dropped. Pull either way.
    pub results: Vec<Outcome>,
}

/// `POST /api/sync/push`: applies a device's changes in one transaction.
async fn push(
    State(engine): State<Engine>,
    caller: Caller,
    Json(req): Json<PushRequest>,
) -> ApiResult<Json<PushResponse>> {
    if !hlc::valid_node(&req.client_id) || req.client_id == crate::engine::SERVER_NODE {
        return Err(ApiError::BadRequest(
            "client_id must be 1-64 letters, digits, _ or -, and not \"server\"".into(),
        ));
    }
    if req.changes.len() > MAX_PUSH {
        return Err(ApiError::BadRequest(format!(
            "at most {MAX_PUSH} changes per push; send the rest in another"
        )));
    }
    let results = engine
        .push(caller.author(), req.client_id, req.changes)
        .await?;
    Ok(Json(PushResponse { results }))
}

#[derive(Debug, Deserialize)]
pub struct PullQuery {
    /// Last seq the device has; 0 for everything.
    #[serde(default)]
    pub since: i64,
    pub limit: Option<i64>,
}

/// A change as the server stores it, with its position in the log.
#[derive(Debug, Serialize)]
pub struct LoggedChange {
    pub seq: i64,
    pub entity: String,
    pub id: String,
    pub field: String,
    pub value: Value,
    pub hlc: String,
    /// Who made it, as tessera named them; empty for changes from before
    /// slate recorded it.
    pub author: String,
    /// The token or app they used; absent when they signed in themselves.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct PullResponse {
    pub changes: Vec<LoggedChange>,
    /// Pass as `since` next time.
    pub cursor: i64,
    /// More changes are waiting; pull again right away.
    pub more: bool,
}

/// `GET /api/sync/pull?since=SEQ&limit=N`: every field whose winning value
/// changed after `since`, oldest first. `since=0` is a full snapshot.
async fn pull(
    State(engine): State<Engine>,
    Query(q): Query<PullQuery>,
) -> ApiResult<Json<PullResponse>> {
    if q.since < 0 {
        return Err(ApiError::BadRequest("since must be 0 or more".into()));
    }
    let limit = q.limit.unwrap_or(MAX_PULL).clamp(1, MAX_PULL);
    let since = q.since;
    let mut changes = engine
        .db
        .call(move |c| {
            let mut stmt = c.prepare_cached(
                "SELECT seq, entity, entity_id, field, value, hlc, author, agent FROM changes
                 WHERE seq > ?1 ORDER BY seq LIMIT ?2",
            )?;
            let rows = stmt
                .query_map([since, limit + 1], |r| {
                    let value: String = r.get(4)?;
                    Ok(LoggedChange {
                        seq: r.get(0)?,
                        entity: r.get(1)?,
                        id: r.get(2)?,
                        field: r.get(3)?,
                        value: serde_json::from_str(&value).unwrap_or(Value::Null),
                        hlc: r.get(5)?,
                        author: r.get(6)?,
                        agent: r.get(7)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
        .await?;
    let more = changes.len() as i64 > limit;
    changes.truncate(limit as usize);
    let cursor = changes.last().map_or(since, |c| c.seq);
    Ok(Json(PullResponse {
        changes,
        cursor,
        more,
    }))
}

#[cfg(test)]
mod tests {
    use crate::testutil::{TestApp, hlc_at};
    use axum::http::StatusCode;
    use serde_json::json;

    #[tokio::test]
    async fn push_applies_changes_and_reports_each() {
        let app = TestApp::new().await;
        let (status, body) = app
            .post(
                "/api/sync/push",
                json!({
                    "client_id": "mac",
                    "changes": [
                        {"entity": "space", "id": "s1", "field": "name", "value": "Work", "hlc": hlc_at(1, "mac")},
                        {"entity": "issue", "id": "i1", "field": "space_id", "value": "s1", "hlc": hlc_at(2, "mac")},
                        {"entity": "issue", "id": "i1", "field": "priority", "value": 9, "hlc": hlc_at(3, "mac")},
                        {"entity": "space", "id": "s1", "field": "name", "value": "Old", "hlc": hlc_at(0, "mac")},
                    ]
                }),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        let r = &body["results"];
        assert_eq!(r[0], json!({"result": "accepted"}));
        assert_eq!(r[1], json!({"result": "accepted"}));
        assert_eq!(r[2]["result"], "rejected");
        assert_eq!(r[2]["code"], "invalid_value");
        assert_eq!(r[3], json!({"result": "stale"}));
    }

    #[tokio::test]
    async fn push_checks_the_client_id() {
        let app = TestApp::new().await;
        for id in ["", "server", "has space"] {
            let (status, body) = app
                .post("/api/sync/push", json!({"client_id": id, "changes": []}))
                .await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{id}");
            assert_eq!(body["error"]["code"], "bad_request");
        }
    }

    #[tokio::test]
    async fn pull_pages_through_the_log_by_cursor() {
        let app = TestApp::new().await;
        let set = |field: &str, value: serde_json::Value, ms| json!({"entity": "space", "id": "s1", "field": field, "value": value, "hlc": hlc_at(ms, "mac")});
        app.post(
            "/api/sync/push",
            json!({"client_id": "mac", "changes": [set("name", json!("Work"), 1), set("key", json!("WRK"), 2), set("deleted", json!(false), 3)]}),
        )
        .await;

        let (status, page) = app.get("/api/sync/pull?since=0&limit=2").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(page["more"], true);
        let fields: Vec<_> = page["changes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["field"].clone())
            .collect();
        assert_eq!(fields, [json!("name"), json!("key")]);
        assert_eq!(page["changes"][0]["value"], "Work");
        assert_eq!(page["changes"][0]["id"], "s1");

        let cursor = page["cursor"].as_i64().unwrap();
        let (_, rest) = app.get(&format!("/api/sync/pull?since={cursor}")).await;
        assert_eq!(rest["more"], false);
        assert_eq!(rest["changes"].as_array().unwrap().len(), 1);
        assert_eq!(rest["changes"][0]["value"], false);

        // An edit moves the field to the end of the log.
        app.post(
            "/api/sync/push",
            json!({"client_id": "mac", "changes": [set("name", json!("Job"), 4)]}),
        )
        .await;
        let last = rest["cursor"].as_i64().unwrap();
        let (_, new) = app.get(&format!("/api/sync/pull?since={last}")).await;
        assert_eq!(new["changes"][0]["value"], "Job");
        let (_, empty) = app
            .get(&format!("/api/sync/pull?since={}", new["cursor"]))
            .await;
        assert_eq!(empty["changes"], json!([]));
        assert_eq!(empty["cursor"], new["cursor"]);
    }

    #[tokio::test]
    async fn pull_rejects_negative_cursor() {
        let (status, _) = TestApp::new().await.get("/api/sync/pull?since=-1").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn push_limits_batch_size() {
        let app = TestApp::new().await;
        let change = json!({"entity": "space", "id": "s", "field": "name", "value": "x", "hlc": hlc_at(1, "mac")});
        let changes = vec![change; super::MAX_PUSH + 1];
        let (status, _) = app
            .post(
                "/api/sync/push",
                json!({"client_id": "mac", "changes": changes}),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn changes_record_who_made_them() {
        use axum::http::Method;
        let app = TestApp::with_tessera().await;
        let me = [
            ("x-tessera-user", "Nikhil"),
            ("x-tessera-via", "session"),
            ("x-tessera-token", "-"),
            ("x-tessera-scope", "read-write"),
        ];
        let n8n = [
            ("x-tessera-user", "Nikhil"),
            ("x-tessera-via", "token"),
            ("x-tessera-token", "n8n"),
            ("x-tessera-scope", "read-write"),
        ];
        let (status, _) = app
            .request_with(
                Method::POST,
                "/api/spaces",
                Some(json!({"id": "w", "name": "Work", "key": "WRK"})),
                &me,
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
        let (status, _) = app
            .request_with(
                Method::POST,
                "/api/sync/push",
                Some(json!({"client_id": "n8n", "changes": [{
                    "entity": "space", "id": "w", "field": "name",
                    "value": "Job", "hlc": hlc_at(60_000, "n8n"),
                }]})),
                &n8n,
            )
            .await;
        assert_eq!(status, StatusCode::OK);

        let (_, body) = app
            .request_with(Method::GET, "/api/sync/pull?since=0", None, &me)
            .await;
        let by_field = |f: &str| {
            body["changes"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| c["field"] == f)
                .unwrap()
                .clone()
        };
        assert_eq!(by_field("key")["author"], "Nikhil");
        assert!(by_field("key").get("agent").is_none(), "signed in himself");
        assert_eq!(by_field("name")["author"], "Nikhil");
        assert_eq!(by_field("name")["agent"], "n8n");
    }
}
