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
        .route("/api/v2/sync/push", post(push))
        .route("/api/v2/sync/pull", get(pull))
        .route("/api/v2/sync/stream", get(stream))
}

/// A stream ends after this long and the browser opens a new one, so a
/// revoked login stops getting news without waiting for the device to pull.
pub const STREAM_LIFETIME: Duration = Duration::from_secs(10 * 60);

/// How often an idle stream sends a `ping` event. Proxies keep the stream
/// open, and the browser, which never sees SSE comments, can tell a quiet
/// stream from a dead one: no event for a few of these means it's gone.
pub const STREAM_KEEP_ALIVE: Duration = Duration::from_secs(20);

/// Most change streams open at once. One user rarely has more than a few
/// devices and tabs open; past this, a new stream is refused and the
/// browser tries again later, so a runaway client can't hold every task.
pub const MAX_STREAMS: usize = 64;

static OPEN_STREAMS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Counts one open stream until it's dropped.
struct StreamSlot;

impl StreamSlot {
    fn take() -> Option<Self> {
        use std::sync::atomic::Ordering;
        let mut now = OPEN_STREAMS.load(Ordering::Relaxed);
        loop {
            if now >= MAX_STREAMS {
                return None;
            }
            match OPEN_STREAMS.compare_exchange_weak(
                now,
                now + 1,
                Ordering::AcqRel,
                Ordering::Relaxed,
            ) {
                Ok(_) => return Some(StreamSlot),
                Err(seen) => now = seen,
            }
        }
    }
}

impl Drop for StreamSlot {
    fn drop(&mut self) {
        OPEN_STREAMS.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
    }
}

/// `GET /api/v2/sync/stream`: server-sent events. Each `changes` event carries
/// the change log's newest seq as `{"cursor": N}`; a device whose own cursor
/// is behind pulls. The first event comes right away, then one after every
/// write. Events can be merged, so only the newest cursor matters. A quiet
/// stream sends a `ping` event (data `{}`) every [`STREAM_KEEP_ALIVE`]. The
/// stream ends on shutdown or after [`STREAM_LIFETIME`].
async fn stream(State(engine): State<Engine>) -> axum::response::Response {
    use axum::response::IntoResponse;
    let Some(slot) = StreamSlot::take() else {
        return (
            axum::http::StatusCode::SERVICE_UNAVAILABLE,
            [(axum::http::header::RETRY_AFTER, "30")],
            "too many change streams are open",
        )
            .into_response();
    };
    events(engine, slot, STREAM_KEEP_ALIVE).into_response()
}

fn events(
    engine: Engine,
    slot: StreamSlot,
    keep_alive: Duration,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let deadline = tokio::time::Instant::now() + STREAM_LIFETIME;
    let start = (engine.subscribe(), engine.closing(), true, slot);
    let events = stream::unfold(
        start,
        move |(mut cursor, mut closing, first, slot)| async move {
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
            Some((Ok(event), (cursor, closing, false, slot)))
        },
    );
    // A real event, not a comment: the browser's EventSource hides comments,
    // and drops events with no data.
    let ping = Event::default().event("ping").data("{}");
    Sse::new(events).keep_alive(KeepAlive::new().interval(keep_alive).event(ping))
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
    /// The server's clock, Unix ms, so a device with a wrong clock can
    /// stamp its changes by the server's time instead.
    pub now: u64,
}

/// `POST /api/v2/sync/push`: applies a device's changes in one transaction.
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
    Ok(Json(PushResponse {
        results,
        now: hlc::wall_ms(),
    }))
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
    /// Who made it, as the login proxy named them; empty for changes from before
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
    /// The server's clock, Unix ms.
    pub now: u64,
}

/// `GET /api/v2/sync/pull?since=SEQ&limit=N`: every field whose winning value
/// changed after `since`, oldest first. `since=0` is a full snapshot. A
/// `since` this copy of the log never gave out, as after a restore from a
/// backup, gets 409 `cursor_unknown`: the device starts over from 0.
async fn pull(
    State(engine): State<Engine>,
    Query(q): Query<PullQuery>,
) -> ApiResult<Json<PullResponse>> {
    if q.since < 0 {
        return Err(ApiError::BadRequest("since must be 0 or more".into()));
    }
    let limit = q.limit.unwrap_or(MAX_PULL).clamp(1, MAX_PULL);
    let since = q.since;
    let page = engine
        .db
        .call(move |c| {
            if !crate::engine::known_cursor(c, since)? {
                return Ok(None);
            }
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
            Ok(Some((rows, crate::engine::last_seq(c)?)))
        })
        .await?;
    let Some((mut changes, newest)) = page else {
        return Err(ApiError::CursorUnknown);
    };
    let more = changes.len() as i64 > limit;
    changes.truncate(limit as usize);
    // Caught up: hand out the log's newest seq, so the device moves past
    // the jump the server makes when it starts (engine::skip_ahead).
    let cursor = if more {
        changes.last().map_or(since, |c| c.seq)
    } else {
        newest.max(since)
    };
    Ok(Json(PullResponse {
        changes,
        cursor,
        more,
        now: hlc::wall_ms(),
    }))
}

#[cfg(test)]
mod tests {
    use crate::auth::Auth;
    use crate::db::Db;
    use crate::testutil::{TestApp, hlc_at};
    use axum::http::StatusCode;
    use serde_json::json;

    #[tokio::test]
    async fn push_applies_changes_and_reports_each() {
        let app = TestApp::new().await;
        let (status, body) = app
            .post(
                "/api/v2/sync/push",
                json!({
                    "client_id": "mac",
                    "changes": [
                        {"entity": "space", "id": "s1", "field": "name", "value": "Work", "hlc": hlc_at(1, "mac")},
                        {"entity": "task", "id": "i1", "field": "space_id", "value": "s1", "hlc": hlc_at(2, "mac")},
                        {"entity": "task", "id": "i1", "field": "priority", "value": 9, "hlc": hlc_at(3, "mac")},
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
                .post("/api/v2/sync/push", json!({"client_id": id, "changes": []}))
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
            "/api/v2/sync/push",
            json!({"client_id": "mac", "changes": [set("name", json!("Work"), 1), set("why", json!("Pay"), 2), set("deleted", json!(false), 3)]}),
        )
        .await;

        let (status, page) = app.get("/api/v2/sync/pull?since=0&limit=2").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(page["more"], true);
        let fields: Vec<_> = page["changes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["field"].clone())
            .collect();
        assert_eq!(fields, [json!("name"), json!("why")]);
        assert_eq!(page["changes"][0]["value"], "Work");
        assert_eq!(page["changes"][0]["id"], "s1");

        let cursor = page["cursor"].as_i64().unwrap();
        let (_, rest) = app.get(&format!("/api/v2/sync/pull?since={cursor}")).await;
        assert_eq!(rest["more"], false);
        assert_eq!(rest["changes"].as_array().unwrap().len(), 1);
        assert_eq!(rest["changes"][0]["value"], false);

        // An edit moves the field to the end of the log.
        app.post(
            "/api/v2/sync/push",
            json!({"client_id": "mac", "changes": [set("name", json!("Job"), 4)]}),
        )
        .await;
        let last = rest["cursor"].as_i64().unwrap();
        let (_, new) = app.get(&format!("/api/v2/sync/pull?since={last}")).await;
        assert_eq!(new["changes"][0]["value"], "Job");
        let (_, empty) = app
            .get(&format!("/api/v2/sync/pull?since={}", new["cursor"]))
            .await;
        assert_eq!(empty["changes"], json!([]));
        assert_eq!(empty["cursor"], new["cursor"]);
    }

    /// Reads the next server-sent event's text, skipping keep-alive pings.
    async fn next_event(body: &mut axum::body::Body) -> Option<String> {
        loop {
            let text = next_frame(body).await?;
            if !text.contains("event: ping") {
                return Some(text);
            }
        }
    }

    /// Reads the next server-sent event's text, pings included.
    async fn next_frame(body: &mut axum::body::Body) -> Option<String> {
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
        let req = Request::get("/api/v2/sync/stream")
            .body(Body::empty())
            .unwrap();
        app.router.clone().oneshot(req).await.unwrap()
    }

    #[tokio::test]
    async fn stream_sends_the_cursor_now_and_after_each_write() {
        let app = TestApp::new().await;
        app.post("/api/v2/spaces", json!({"name": "Work"})).await;
        let res = open_stream(&app).await;
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(res.headers()["content-type"], "text/event-stream");
        let mut body = res.into_body();

        let first = next_event(&mut body).await.unwrap();
        assert!(first.contains("event: changes"), "{first}");
        assert!(first.contains("retry: 2000"), "{first}");
        let (_, pulled) = app.get("/api/v2/sync/pull?since=0").await;
        assert_eq!(cursor_of(&first), pulled["cursor"].as_i64().unwrap());

        // A REST write and a device push both move it.
        app.post("/api/v2/spaces", json!({"name": "Home"})).await;
        let second = cursor_of(&next_event(&mut body).await.unwrap());
        assert!(second > cursor_of(&first));
        app.post(
            "/api/v2/sync/push",
            json!({"client_id": "mac", "changes": [
                {"entity": "space", "id": "s9", "field": "name", "value": "X", "hlc": hlc_at(1, "mac")}
            ]}),
        )
        .await;
        let third = cursor_of(&next_event(&mut body).await.unwrap());
        assert!(third > second);
        let (_, pulled) = app.get("/api/v2/sync/pull?since=0").await;
        assert_eq!(third, pulled["cursor"].as_i64().unwrap());
    }

    #[tokio::test]
    async fn quiet_stream_sends_ping_events() {
        use axum::response::IntoResponse;
        let app = TestApp::new().await;
        let slot = super::StreamSlot::take().unwrap();
        let res = super::events(
            app.engine.clone(),
            slot,
            std::time::Duration::from_millis(50),
        )
        .into_response();
        let mut body = res.into_body();
        let first = next_frame(&mut body).await.unwrap();
        assert!(first.contains("event: changes"), "{first}");
        // Nothing changes, so the next thing is a ping the browser can see:
        // a named event with data, not a comment.
        let ping = next_frame(&mut body).await.unwrap();
        assert_eq!(ping, "event: ping\ndata: {}\n\n");
    }

    #[tokio::test]
    async fn stale_pushes_send_no_event() {
        let app = TestApp::new().await;
        let change = json!({"entity": "space", "id": "s1", "field": "name", "value": "W", "hlc": hlc_at(5, "mac")});
        app.post(
            "/api/v2/sync/push",
            json!({"client_id": "mac", "changes": [change.clone()]}),
        )
        .await;
        let mut rx = app.engine.subscribe();
        rx.borrow_and_update();
        let (_, body) = app
            .post(
                "/api/v2/sync/push",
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
        let app = TestApp::with_proxy().await;
        assert_eq!(open_stream(&app).await.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn pull_rejects_negative_cursor() {
        let (status, _) = TestApp::new().await.get("/api/v2/sync/pull?since=-1").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn push_limits_batch_size() {
        let app = TestApp::new().await;
        let change = json!({"entity": "space", "id": "s", "field": "name", "value": "x", "hlc": hlc_at(1, "mac")});
        let changes = vec![change; super::MAX_PUSH + 1];
        let (status, _) = app
            .post(
                "/api/v2/sync/push",
                json!({"client_id": "mac", "changes": changes}),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn changes_record_who_made_them() {
        use axum::http::Method;
        let app = TestApp::with_proxy().await;
        let me = [
            ("x-auth-user", "Nikhil"),
            ("x-auth-via", "session"),
            ("x-auth-agent", "-"),
            ("x-auth-scope", "read-write"),
        ];
        let n8n = [
            ("x-auth-user", "Nikhil"),
            ("x-auth-via", "token"),
            ("x-auth-agent", "n8n"),
            ("x-auth-scope", "read-write"),
        ];
        let (status, _) = app
            .request_with(
                Method::POST,
                "/api/v2/spaces",
                Some(json!({"id": "w", "name": "Work", "why": "Pay"})),
                &me,
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
        let (status, _) = app
            .request_with(
                Method::POST,
                "/api/v2/sync/push",
                Some(json!({"client_id": "n8n", "changes": [{
                    "entity": "space", "id": "w", "field": "name",
                    "value": "Job", "hlc": hlc_at(60_000, "n8n"),
                }]})),
                &n8n,
            )
            .await;
        assert_eq!(status, StatusCode::OK);

        let (_, body) = app
            .request_with(Method::GET, "/api/v2/sync/pull?since=0", None, &me)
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
        assert_eq!(by_field("why")["author"], "Nikhil");
        assert!(by_field("why").get("agent").is_none(), "signed in himself");
        assert_eq!(by_field("name")["author"], "Nikhil");
        assert_eq!(by_field("name")["agent"], "n8n");
    }

    /// Pushes one change setting the space's name.
    async fn rename(app: &TestApp, name: &str, ms: u64) {
        let (status, _) = app
            .post(
                "/api/v2/sync/push",
                json!({"client_id": "mac", "changes": [
                    {"entity": "space", "id": "s1", "field": "name", "value": name, "hlc": hlc_at(ms, "mac")},
                ]}),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
    }

    async fn cursor_after(app: &TestApp, since: i64) -> (StatusCode, serde_json::Value) {
        app.get(&format!("/api/v2/sync/pull?since={since}")).await
    }

    fn wait_a_moment() {
        // Each start jumps the log's seq to the clock, in ms.
        std::thread::sleep(std::time::Duration::from_millis(20));
    }

    #[tokio::test]
    async fn a_restart_keeps_every_cursor_good() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("slate.db");
        let app = TestApp::on(Db::open(&path).unwrap(), Auth::Dev("dev".into())).await;
        rename(&app, "Work", 1).await;
        let (_, first) = cursor_after(&app, 0).await;
        let mine = first["cursor"].as_i64().unwrap();
        drop(app);

        wait_a_moment();
        let app = TestApp::on(Db::open(&path).unwrap(), Auth::Dev("dev".into())).await;
        // Nothing new: the device moves to the log's end, past the jump.
        let (status, page) = cursor_after(&app, mine).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(page["changes"], json!([]));
        let end = page["cursor"].as_i64().unwrap();
        assert!(end > mine);
        rename(&app, "Home", 2).await;
        let (status, page) = cursor_after(&app, end).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(page["changes"][0]["value"], "Home");
        // A device that slept through the restart still gets the change.
        let (_, page) = cursor_after(&app, mine).await;
        assert_eq!(page["changes"][0]["value"], "Home");
    }

    #[tokio::test]
    async fn a_restored_log_turns_away_cursors_it_never_gave() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("slate.db");
        let backup = dir.path().join("backup.db");
        let app = TestApp::on(Db::open(&path).unwrap(), Auth::Dev("dev".into())).await;
        rename(&app, "Work", 1).await;
        let (_, page) = cursor_after(&app, 0).await;
        let before_backup = page["cursor"].as_i64().unwrap();
        let to = backup.to_str().unwrap().to_owned();
        app.engine
            .db
            .call(move |c| Ok(c.execute("VACUUM INTO ?1", [to])?))
            .await
            .unwrap();
        // Written after the backup, so lost by the restore.
        rename(&app, "Lost", 2).await;
        let (_, page) = cursor_after(&app, before_backup).await;
        let after_backup = page["cursor"].as_i64().unwrap();
        drop(app);

        wait_a_moment();
        let app = TestApp::on(Db::open(&backup).unwrap(), Auth::Dev("dev".into())).await;
        // The restored copy never handed out this cursor: start over.
        let (status, body) = cursor_after(&app, after_backup).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["error"]["code"], "cursor_unknown");
        // Still turned away once the restored copy has moved on.
        rename(&app, "New", 3).await;
        let (status, _) = cursor_after(&app, after_backup).await;
        assert_eq!(status, StatusCode::CONFLICT);
        // A device from before the backup is fine, and so is a fresh start.
        let (status, page) = cursor_after(&app, before_backup).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(page["changes"][0]["value"], "New");
        let (status, _) = cursor_after(&app, 0).await;
        assert_eq!(status, StatusCode::OK);
    }

    #[tokio::test]
    async fn a_cursor_past_the_log_is_turned_away() {
        let app = TestApp::new().await;
        rename(&app, "Work", 1).await;
        let (_, page) = cursor_after(&app, 0).await;
        let end = page["cursor"].as_i64().unwrap();
        let (status, _) = cursor_after(&app, end).await;
        assert_eq!(status, StatusCode::OK);
        let (status, _) = cursor_after(&app, end + 1).await;
        assert_eq!(status, StatusCode::CONFLICT);
    }

    #[tokio::test]
    async fn push_and_pull_say_what_time_the_server_has() {
        let app = TestApp::new().await;
        let before = crate::hlc::wall_ms();
        let (_, pushed) = app
            .post(
                "/api/v2/sync/push",
                json!({"client_id": "mac", "changes": []}),
            )
            .await;
        let (_, pulled) = app.get("/api/v2/sync/pull?since=0").await;
        let after = crate::hlc::wall_ms();
        for now in [&pushed["now"], &pulled["now"]] {
            let now = now.as_u64().unwrap();
            assert!(before <= now && now <= after);
        }
    }

    /// Every winning field a server holds, as a device would pull it.
    async fn state(app: &TestApp) -> std::collections::BTreeMap<String, serde_json::Value> {
        let (_, page) = app.get("/api/v2/sync/pull?since=0&limit=1000").await;
        page["changes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                (
                    format!("{}/{}/{}", c["entity"], c["id"], c["field"]),
                    c["value"].clone(),
                )
            })
            .collect()
    }

    /// Two devices edit links and a canvas while offline, then sync, in
    /// either order: both orders end the same, one row per link and per
    /// placement, and each drag keeps its x, y, width and height together.
    #[tokio::test]
    async fn links_and_canvases_from_two_devices_converge_in_any_order() {
        use crate::engine::{canvas_id, placement_id};
        use crate::links::link_id;
        let canvas = canvas_id("p1");
        let place = placement_id(&canvas, "t1");
        let link = link_id("t2", "t1", "relates");
        // Both devices make the same link, from either end: the same id.
        assert_eq!(link, link_id("t1", "t2", "relates"));
        let row = |entity: &str, id: &str, field: &str, value: serde_json::Value, hlc: &str| json!({"entity": entity, "id": id, "field": field, "value": value, "hlc": hlc});
        // What both devices start from, already on the server.
        let base: Vec<serde_json::Value> = {
            let h = |ms| hlc_at(ms, "seed");
            vec![
                row("space", "s1", "name", json!("Work"), &h(1)),
                row("topic", "p1", "space_id", json!("s1"), &h(3)),
                row("topic", "p1", "name", json!("Launch"), &h(4)),
                row("task", "t1", "space_id", json!("s1"), &h(5)),
                row("task", "t1", "title", json!("Read the paper"), &h(6)),
                row("task", "t2", "space_id", json!("s1"), &h(7)),
                row("task", "t2", "title", json!("Try it"), &h(8)),
            ]
        };
        let (a, b) = (|ms| hlc_at(ms, "mac"), |ms| hlc_at(ms, "phone"));
        let mac = vec![
            row("canvas", &canvas, "topic_id", json!("p1"), &a(10)),
            row("placement", &place, "canvas_id", json!(canvas), &a(11)),
            row("placement", &place, "task_id", json!("t1"), &a(12)),
            row("placement", &place, "rect", json!("0,0,232,96"), &a(13)),
            row("link", &link, "from_id", json!("t1"), &a(14)),
            row("link", &link, "to_id", json!("t2"), &a(15)),
            row("link", &link, "kind", json!("relates"), &a(16)),
            row("frame", "f1", "canvas_id", json!(canvas), &a(17)),
            row("frame", "f1", "name", json!("Reading"), &a(18)),
            row("frame", "f1", "rect", json!("0,0,600,400"), &a(19)),
            // Then the mac removes the link and drags the card again.
            row("link", &link, "deleted", json!(true), &a(30)),
            row("placement", &place, "rect", json!("40,60,300,120"), &a(31)),
        ];
        let phone = vec![
            row("canvas", &canvas, "topic_id", json!("p1"), &b(20)),
            row("placement", &place, "canvas_id", json!(canvas), &b(21)),
            row("placement", &place, "task_id", json!("t1"), &b(22)),
            row("placement", &place, "rect", json!("500,500,232,96"), &b(23)),
            // Made from the other end, it still writes the ends in id order.
            row("link", &link, "from_id", json!("t1"), &b(24)),
            row("link", &link, "to_id", json!("t2"), &b(25)),
            row("link", &link, "kind", json!("relates"), &b(26)),
            row("link", &link, "deleted", json!(false), &b(27)),
            row("frame", "f1", "name", json!("Papers"), &b(28)),
            // The phone takes the card off later than the mac's last drag.
            row("placement", &place, "deleted", json!(true), &b(40)),
        ];
        let mut ends = Vec::new();
        for first_mac in [true, false] {
            let app = TestApp::new().await;
            let push = |client: &str, changes: &Vec<serde_json::Value>| {
                app.post(
                    "/api/v2/sync/push",
                    json!({"client_id": client, "changes": changes}),
                )
            };
            let (status, out) = push("seed", &base).await;
            assert_eq!(status, StatusCode::OK, "{out}");
            let order = if first_mac {
                [("mac", &mac), ("phone", &phone)]
            } else {
                [("phone", &phone), ("mac", &mac)]
            };
            for (client, changes) in order {
                let (status, out) = push(client, changes).await;
                assert_eq!(status, StatusCode::OK, "{out}");
                for r in out["results"].as_array().unwrap() {
                    assert_ne!(r["result"], "rejected", "{client}: {out}");
                }
            }
            let rows: (i64, i64, String, bool) = app
                .engine
                .db
                .call(move |c| {
                    Ok(c.query_row(
                        "SELECT (SELECT count(*) FROM links), (SELECT count(*) FROM placements),
                                (SELECT rect FROM placements), (SELECT deleted FROM links)",
                        [],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )?)
                })
                .await
                .unwrap();
            // One link and one placement; the newest drag whole; the link
            // the mac removed after the phone made it stays removed.
            assert_eq!(rows, (1, 1, "40,60,300,120".to_owned(), true));
            ends.push(state(&app).await);
        }
        assert_eq!(ends[0], ends[1]);
        let end = &ends[0];
        let at = |e: &str, id: &str, f: &str| end[&format!("\"{e}\"/\"{id}\"/\"{f}\"")].clone();
        assert_eq!(at("frame", "f1", "name"), "Papers");
        assert_eq!(at("placement", &place, "deleted"), true);
        assert_eq!(at("link", &link, "from_id"), "t1");
        assert_eq!(at("link", &link, "to_id"), "t2");
    }
}
