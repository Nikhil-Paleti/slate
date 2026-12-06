//! `/mcp`: slate as an MCP server, so Claude and other agents can read and
//! change issues.
//!
//! Streamable HTTP, stateless: every request is one JSON-RPC message POSTed to
//! `/mcp`, answered with one JSON body. No sessions and no server-sent events,
//! because nothing here runs long or pushes on its own. Callers sign in through
//! tessera like any other (Caddy asks tessera's `/verify/mcp`), and their writes
//! go through the change engine with the agent as author, so the web app shows
//! who changed what.

mod names;
mod projects;
mod read;
pub mod tools;
mod write;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{Value, json};

use crate::auth::Caller;
use crate::engine::Engine;

/// MCP versions slate speaks, newest first.
pub const PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

pub fn routes() -> Router<Engine> {
    Router::new().route("/mcp", post(handle).get(no_stream).delete(no_stream))
}

/// slate never opens a server-sent event stream or keeps sessions.
async fn no_stream() -> Response {
    (
        StatusCode::METHOD_NOT_ALLOWED,
        [(header::ALLOW, "POST")],
        "slate's MCP server answers POST only",
    )
        .into_response()
}

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;

/// What the server tells a model when it connects.
const INSTRUCTIONS: &str = "slate is Nikhil's task tracker. Issues live in spaces \
(usually Work, key WRK, and Personal, key PER) and have short ids like WRK-12; use \
those ids when you talk about an issue. Start with list_spaces to learn the spaces, \
projects and labels, then search with list_issues before creating, so you don't add \
duplicates. Everything you change is marked as yours in Nikhil's app, and he can undo \
it. Don't delete or cancel work unless he asked you to.";

async fn handle(
    State(engine): State<Engine>,
    caller: Caller,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !same_origin(&headers) {
        return (StatusCode::FORBIDDEN, "cross-origin request").into_response();
    }
    let msg: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(error(Value::Null, PARSE_ERROR, &e.to_string())),
            )
                .into_response();
        }
    };
    let Some(obj) = msg.as_object() else {
        return (
            StatusCode::BAD_REQUEST,
            Json(error(
                Value::Null,
                INVALID_REQUEST,
                "send one JSON-RPC message per request; batches aren't supported",
            )),
        )
            .into_response();
    };
    // Notifications and responses to us need no answer.
    let (Some(id), Some(method)) = (obj.get("id"), obj.get("method").and_then(Value::as_str))
    else {
        return StatusCode::ACCEPTED.into_response();
    };
    let id = id.clone();
    let params = obj.get("params").cloned().unwrap_or(Value::Null);
    let answer = match method {
        "initialize" => Ok(initialize(&params)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools::list() })),
        "tools/call" => tools::call(&engine, &caller, &params).await,
        other => Err((METHOD_NOT_FOUND, format!("slate has no method {other:?}"))),
    };
    Json(match answer {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, message)) => error(id, code, &message),
    })
    .into_response()
}

fn initialize(params: &Value) -> Value {
    let asked = params["protocolVersion"].as_str().unwrap_or_default();
    let version = PROTOCOL_VERSIONS
        .iter()
        .find(|v| **v == asked)
        .unwrap_or(&PROTOCOL_VERSIONS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": "slate", "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS,
    })
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// A browser page on another site may not drive the server (the spec asks
/// servers to check `Origin`). Agents send no `Origin` at all.
fn same_origin(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN) else {
        return true;
    };
    let host = headers
        .get("x-forwarded-host")
        .or_else(|| headers.get(header::HOST))
        .and_then(|h| h.to_str().ok());
    let origin_host = origin
        .to_str()
        .ok()
        .and_then(|o| o.split_once("://"))
        .map(|(_, rest)| rest);
    matches!((origin_host, host), (Some(o), Some(h)) if o.eq_ignore_ascii_case(h))
}

#[cfg(test)]
pub(crate) mod test {
    use crate::testutil::TestApp;
    use axum::http::{Method, StatusCode};
    use serde_json::{Value, json};

    /// Sends one JSON-RPC request and returns its `result`, or panics.
    pub async fn call(app: &TestApp, method: &str, params: Value) -> Value {
        let (status, body) = app
            .post(
                "/mcp",
                json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["id"], 1);
        assert!(body.get("error").is_none(), "{body}");
        body["result"].clone()
    }

    /// Calls a tool and returns its JSON answer, or panics if it failed.
    pub async fn tool(app: &TestApp, name: &str, args: Value) -> Value {
        let r = call(app, "tools/call", json!({"name": name, "arguments": args})).await;
        let text = r["content"][0]["text"].as_str().unwrap_or_default();
        assert_eq!(r["isError"], false, "{name}: {text}");
        serde_json::from_str(text).unwrap()
    }

    /// Calls a tool that should fail and returns its message.
    pub async fn tool_error(app: &TestApp, name: &str, args: Value) -> String {
        let r = call(app, "tools/call", json!({"name": name, "arguments": args})).await;
        assert_eq!(r["isError"], true, "{name} should fail: {r}");
        r["content"][0]["text"].as_str().unwrap().to_owned()
    }

    /// Work (WRK) with a Launch project and a bug label, Personal (PER), a
    /// shared errand label, and a few issues.
    pub async fn seed(app: &TestApp) {
        let post = |uri: &'static str, body: Value| async move {
            let (status, out) = app.post(uri, body).await;
            assert_eq!(status, StatusCode::CREATED, "{out}");
        };
        post(
            "/api/spaces",
            json!({"id": "w", "name": "Work", "key": "WRK", "position": "a"}),
        )
        .await;
        post(
            "/api/spaces",
            json!({"id": "p", "name": "Personal", "key": "PER", "position": "b"}),
        )
        .await;
        post(
            "/api/labels",
            json!({"id": "bug", "space_id": "w", "name": "bug", "color": "#ff0000"}),
        )
        .await;
        post(
            "/api/labels",
            json!({"id": "errand", "space_id": null, "name": "errand", "color": "#00ff00"}),
        )
        .await;
        post(
            "/api/projects",
            json!({"id": "launch", "space_id": "w", "name": "Launch", "status": "active"}),
        )
        .await;
        post("/api/issues", json!({"id": "a", "space_id": "w", "title": "Fix login bug", "priority": 1, "labels": ["bug"], "project_id": "launch"})).await;
        post("/api/issues", json!({"id": "b", "space_id": "w", "title": "Write launch post", "status": "done", "project_id": "launch"})).await;
        post("/api/issues", json!({"id": "c", "space_id": "p", "title": "Buy groceries", "due": "2026-12-07", "labels": ["errand"]})).await;
    }

    #[tokio::test]
    async fn initialize_agrees_on_a_version() {
        let app = TestApp::new().await;
        let r = call(&app, "initialize", json!({"protocolVersion": "2025-03-26"})).await;
        assert_eq!(r["protocolVersion"], "2025-03-26");
        assert_eq!(r["serverInfo"]["name"], "slate");
        assert!(r["capabilities"]["tools"].is_object());
        let r = call(&app, "initialize", json!({"protocolVersion": "2099-01-01"})).await;
        assert_eq!(r["protocolVersion"], super::PROTOCOL_VERSIONS[0]);
        assert_eq!(call(&app, "ping", json!({})).await, json!({}));
    }

    #[tokio::test]
    async fn notifications_get_202() {
        let app = TestApp::new().await;
        let (status, body) = app
            .post(
                "/mcp",
                json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            )
            .await;
        assert_eq!(status, StatusCode::ACCEPTED);
        assert_eq!(body, Value::Null);
    }

    #[tokio::test]
    async fn bad_messages() {
        let app = TestApp::new().await;
        let (status, body) = app
            .post("/mcp", json!({"jsonrpc": "2.0", "id": 7, "method": "nope"}))
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["id"], 7);
        assert_eq!(body["error"]["code"], -32601);

        let (status, body) = app.post("/mcp", json!([{"jsonrpc": "2.0"}])).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"]["code"], -32600);

        let (status, _) = app.get("/mcp").await;
        assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    }

    #[tokio::test]
    async fn other_sites_are_turned_away() {
        let app = TestApp::new().await;
        let ping = json!({"jsonrpc": "2.0", "id": 1, "method": "ping"});
        let (status, _) = app
            .request_with(
                Method::POST,
                "/mcp",
                Some(ping.clone()),
                &[
                    ("origin", "https://evil.example"),
                    ("host", "slate.example"),
                ],
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = app
            .request_with(
                Method::POST,
                "/mcp",
                Some(ping),
                &[
                    ("origin", "https://slate.example"),
                    ("host", "slate.example"),
                ],
            )
            .await;
        assert_eq!(status, StatusCode::OK);
    }

    #[tokio::test]
    async fn needs_a_caller() {
        let app = TestApp::with_tessera().await;
        let (status, _) = app
            .post("/mcp", json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}))
            .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        // A read-only token may still POST here; the tools that write refuse it.
        let read = [
            ("x-tessera-user", "Nikhil"),
            ("x-tessera-via", "token"),
            ("x-tessera-token", "n8n"),
            ("x-tessera-scope", "read"),
        ];
        let (status, body) = app
            .request_with(
                Method::POST,
                "/mcp",
                Some(json!({"jsonrpc": "2.0", "id": 1, "method": "ping"})),
                &read,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
}
