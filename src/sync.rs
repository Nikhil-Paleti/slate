//! Sync endpoints for local-first clients.
//!
//! A device keeps its own SQLite copy and an outbox of field changes, each
//! stamped with its hybrid logical clock. It pushes the outbox, then pulls
//! everything the server has after its cursor, and applies both sides with
//! the same last-writer-wins rule, so every device ends up with the same
//! data.

use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use crate::engine::{Change, Engine, Outcome};
use crate::error::{ApiError, ApiResult};
use crate::hlc;

/// Most changes accepted in one push.
pub const MAX_PUSH: usize = 1000;

pub fn routes() -> Router<Engine> {
    Router::new().route("/api/sync/push", post(push))
}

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
    let results = engine.push(req.client_id, req.changes).await?;
    Ok(Json(PushResponse { results }))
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
}
