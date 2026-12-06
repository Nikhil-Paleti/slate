//! Sync endpoints for local-first clients.
//!
//! A device keeps its own SQLite copy and an outbox of field changes, each
//! stamped with its hybrid logical clock. It pushes the outbox, then pulls
//! everything the server has after its cursor, and applies both sides with
//! the same last-writer-wins rule, so every device ends up with the same
//! data. A device that's open keeps a change stream open too, which tells it
//! when there's something new to pull.

use std::convert::Infallible;
use std::time::Duration;

use axum::extract::{Query, State};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::stream::{self, Stream};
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
        .route("/api/sync/stream", get(stream))
}

/// A stream ends after this long and the browser opens a new one, so a
/// revoked login stops getting news without waiting for the device to pull.
pub const STREAM_LIFETIME: Duration = Duration::from_secs(10 * 60);

/// How often an idle stream sends a comment, so proxies keep it open.
pub const STREAM_KEEP_ALIVE: Duration = Duration::from_secs(20);

/// `GET /api/sync/stream`: server-sent events. Each `changes` event carries
/// the change log's newest seq as `{"cursor": N}`; a device whose own cursor
/// is behind pulls. The first event comes right away, then one after every
/// write. Events can be merged, so only the newest cursor matters. The
/// stream ends on shutdown or after [`STREAM_LIFETIME`].
async fn stream(
    State(engine): State<Engine>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let deadline = tokio::time::Instant::now() + STREAM_LIFETIME;
    let start = (engine.subscribe(), engine.closing(), true);
    let events = stream::unfold(start, move |(mut cursor, mut closing, first)| async move {
        if *closing.borrow() {
            return None;
        }
        if !first {
            tokio::select! {
                changed = cursor.changed() => changed.ok()?,
                _ = closing.wait_for(|c| *c) => return None,
                _ = tokio::time::sleep_until(deadline) => return None,
            }
        }
        let seq = *cursor.borrow_and_update();
        let mut event = Event::default()
            .event("changes")
            .data(format!("{{\"cursor\":{seq}}}"));
        if first {
            // How long the browser waits before opening a new stream.
            event = event.retry(Duration::from_secs(2));
        }
        Some((Ok(event), (cursor, closing, false)))
    });
    Sse::new(events).keep_alive(KeepAlive::new().interval(STREAM_KEEP_ALIVE))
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

    /// Reads the next server-sent event's text, skipping keep-alive comments.
    async fn next_event(body: &mut axum::body::Body) -> Option<String> {
        use http_body_util::BodyExt;
        loop {
            let frame = tokio::time::timeout(std::time::Duration::from_secs(5), body.frame())
                .await
                .expect("an event within 5s")?
                .unwrap();
            let text = String::from_utf8(frame.into_data().unwrap().to_vec()).unwrap();
            if !text.starts_with(':') {
                return Some(text);
            }
        }
    }

    fn cursor_of(event: &str) -> i64 {
        let data = event
            .lines()
            .find_map(|l| l.strip_prefix("data: "))
            .expect("a data line");
        serde_json::from_str::<serde_json::Value>(data).unwrap()["cursor"]
            .as_i64()
            .unwrap()
    }

    async fn open_stream(app: &TestApp) -> axum::response::Response {
        use axum::body::Body;
        use axum::http::Request;
        use tower::ServiceExt;
        let req = Request::get("/api/sync/stream")
            .body(Body::empty())
            .unwrap();
        app.router.clone().oneshot(req).await.unwrap()
    }

    #[tokio::test]
    async fn stream_sends_the_cursor_now_and_after_each_write() {
        let app = TestApp::new().await;
        app.post("/api/spaces", json!({"name": "Work", "key": "WRK"}))
            .await;
        let res = open_stream(&app).await;
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(res.headers()["content-type"], "text/event-stream");
        let mut body = res.into_body();

        let first = next_event(&mut body).await.unwrap();
        assert!(first.contains("event: changes"), "{first}");
        assert!(first.contains("retry: 2000"), "{first}");
        let (_, pulled) = app.get("/api/sync/pull?since=0").await;
        assert_eq!(cursor_of(&first), pulled["cursor"].as_i64().unwrap());

        // A REST write and a device push both move it.
        app.post("/api/spaces", json!({"name": "Home", "key": "PER"}))
            .await;
        let second = cursor_of(&next_event(&mut body).await.unwrap());
        assert!(second > cursor_of(&first));
        app.post(
            "/api/sync/push",
            json!({"client_id": "mac", "changes": [
                {"entity": "space", "id": "s9", "field": "name", "value": "X", "hlc": hlc_at(1, "mac")}
            ]}),
        )
        .await;
        let third = cursor_of(&next_event(&mut body).await.unwrap());
        assert!(third > second);
        let (_, pulled) = app.get("/api/sync/pull?since=0").await;
        assert_eq!(third, pulled["cursor"].as_i64().unwrap());
    }

    #[tokio::test]
    async fn stale_pushes_send_no_event() {
        let app = TestApp::new().await;
        let change = json!({"entity": "space", "id": "s1", "field": "name", "value": "W", "hlc": hlc_at(5, "mac")});
        app.post(
            "/api/sync/push",
            json!({"client_id": "mac", "changes": [change.clone()]}),
        )
        .await;
        let mut rx = app.engine.subscribe();
        rx.borrow_and_update();
        let (_, body) = app
            .post(
                "/api/sync/push",
                json!({"client_id": "mac", "changes": [change]}),
            )
            .await;
        assert_eq!(body["results"][0]["result"], "stale");
        assert!(!rx.has_changed().unwrap(), "nothing was logged");
    }

    #[tokio::test]
    async fn stream_ends_when_the_server_closes() {
        let app = TestApp::new().await;
        let mut body = open_stream(&app).await.into_body();
        next_event(&mut body).await.unwrap();
        app.engine.close();
        assert_eq!(next_event(&mut body).await, None);
        // And a stream opened while closing ends straight away.
        let mut late = open_stream(&app).await.into_body();
        assert_eq!(next_event(&mut late).await, None);
    }

    #[tokio::test]
    async fn stream_needs_a_login() {
        let app = TestApp::with_tessera().await;
        assert_eq!(open_stream(&app).await.status(), StatusCode::UNAUTHORIZED);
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
