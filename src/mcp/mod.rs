//! `/mcp`: slate as an MCP server, so Claude and other agents can read and
//! change tasks.
//!
//! Streamable HTTP, stateless: every request is one JSON-RPC message POSTed to
//! `/mcp`, answered with one JSON body. No sessions and no server-sent events,
//! because nothing here runs long or pushes on its own. Callers come through
//! the login proxy like any other request; MCP clients that sign in with OAuth
//! need a proxy that serves OAuth for `/mcp` (deploy/Caddyfile has one setup). Their
//! writes go through the change engine with the agent as author, so the web app shows
//! who changed what.

pub(crate) mod batch;
mod bulk;
mod canvas;
mod changes;
mod checklist;
pub(crate) mod context;
mod delete;
mod files;
mod habits;
mod history;
mod links;
mod names;
pub(crate) mod old_space;
mod order;
#[cfg(test)]
mod parity;
mod read;
pub(crate) mod renamed;
mod settings;
pub(crate) mod spaces;
mod time;
mod today;
pub mod tools;
mod topics;
mod write;

use axum::Extension;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{Value, json};

use crate::auth::Caller;
use crate::engine::Engine;

/// MCP versions slate speaks, newest first.
pub const PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

pub fn routes() -> Router<Engine> {
    Router::new().route(
        "/mcp",
        post(handle)
            .get(no_stream)
            .delete(no_stream)
            .layer(axum::extract::DefaultBodyLimit::max(files::MAX_CALL)),
    )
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
const INSTRUCTIONS: &str = "slate is the owner's task tracker. Each task has a short id like \
7k3m9x2q, random and always 8 characters: use it in your calls, and call a task by its title \
when you talk to the owner, who doesn't see ids. An id from before, like PER-12, still finds its \
task. Start with get_context: the spaces, topics, labels, habits and work in progress; today \
shows what the day holds. Every new task needs an estimate and do_on, the day to do it: ask the \
owner when you don't know them, and don't make them up. A task with no status is a note: \
something to keep that isn't a step to do yet, like a link, an idea or a course. Make one with \
create_task and status none, which needs no plan, find them with list_tasks and kind note, and \
give one a status, an estimate and a day with update_task once it becomes work. Notes take no \
time, and task lists and counts skip them. A description can show pictures: add_file \
adds one, and get_file shows you the one behind slate-file:ID. Something to do \
over and over, like bills every month, is one task with repeats, not a row of them; a habit is \
for what the owner tracks a streak of. create_task refuses a near duplicate of an open \
task and names it, so you rarely need to search first. For more than one change, use batch: up to \
50 steps in one call, all or nothing. Any task can hold a checklist (like a shopping list): add to \
it with add_checklist_items and tick items with update_checklist_item. Two tasks or notes can be \
related, or one task can block another (related_to and blocked_by): there are no subtasks, so \
work that takes several tasks is tasks related to each other. Spaces (list_spaces) are \
what the owner keeps apart or keeps coming back to, like work, cooking or a language; any number \
can be active. A task can be in one topic and in any number of spaces, or in none (list_tasks with \
no_space true); a topic is in at least one space, and its tasks are in all of the topic's spaces. \
The first space is the main one: time counts there. Each topic and space has a canvas where tasks \
and notes sit as cards, grouped in frames and joined by links (link_tasks): get_canvas shows it as \
an outline, and place_on_canvas puts a card beside a related one or in a frame; you never give \
positions. The owner tracks time on tasks, and slate has no timers: log_time adds work once it's \
done, update_time and delete_time fix it, and time_report shows where it went. Log time only when \
asked. What you change is named as yours in its history, and the owner can undo it. Don't delete \
or cancel work unless asked to. The owner also keeps habits (list_habits, check_in): tick one only \
when told it was done.";

async fn handle(
    State(engine): State<Engine>,
    caller: Caller,
    files: Option<Extension<crate::files::Files>>,
    body: Bytes,
) -> Response {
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
        "tools/call" => tools::call(&engine, &caller, files.map(|Extension(f)| f), &params).await,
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

#[cfg(test)]
pub(crate) mod test {
    use crate::testutil::TestApp;
    use axum::http::{Method, StatusCode};
    use serde_json::{Value, json};

    /// Most tests aren't about plans, so a new task that says nothing of one
    /// gets one here, in Backlog unless it says; one that is says `estimate`
    /// or `do_on`, null or not.
    fn planned(tool: &str, args: &mut Value) {
        if tool == "batch" {
            for step in args["steps"].as_array_mut().into_iter().flatten() {
                let name = step["tool"].as_str().unwrap_or_default().to_owned();
                planned(&name, &mut step["args"]);
            }
        }
        let says = ["estimate", "estimate_minutes", "do_on", "do_at"]
            .iter()
            .any(|k| args.get(k).is_some());
        let note = args["kind"] == "note" || args["status"] == "none";
        if tool != "create_task" || says || note {
            return;
        }
        args["estimate"] = json!(30);
        args["do_on"] = json!("2026-12-09");
        if args["status"].is_null() {
            args["status"] = json!("backlog");
        }
    }

    /// Sends one JSON-RPC request and returns its `result`, or panics.
    pub async fn call(app: &TestApp, method: &str, mut params: Value) -> Value {
        if method == "tools/call" {
            let name = params["name"].as_str().unwrap_or_default().to_owned();
            planned(&name, &mut params["arguments"]);
        }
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

    /// Nikhil, signed in himself (ignored in dev mode).
    pub const ME: [(&str, &str); 4] = [
        ("x-auth-user", "Nikhil"),
        ("x-auth-via", "session"),
        ("x-auth-agent", "-"),
        ("x-auth-scope", "read-write"),
    ];

    /// Calls a tool as an agent token and returns the tool's result.
    pub async fn tool_as(app: &TestApp, agent: &str, name: &str, mut args: Value) -> Value {
        planned(name, &mut args);
        let headers = [
            ("x-auth-user", "Nikhil"),
            ("x-auth-via", "token"),
            ("x-auth-agent", agent),
            ("x-auth-scope", "read-write"),
        ];
        let (status, body) = app
            .request_with(
                Method::POST,
                "/mcp",
                Some(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                            "params": {"name": name, "arguments": args}})),
                &headers,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["result"].clone()
    }

    /// Calls a tool and returns its JSON answer, or panics if it failed.
    pub async fn tool(app: &TestApp, name: &str, args: Value) -> Value {
        let r = call(app, "tools/call", json!({"name": name, "arguments": args})).await;
        let text = r["content"][0]["text"].as_str().unwrap_or_default();
        assert_eq!(r["isError"], false, "{name}: {text}");
        serde_json::from_str(text).unwrap()
    }

    /// The list under `field` of an answer.
    pub fn items(out: &Value, field: &str) -> Vec<Value> {
        out[field].as_array().expect("a list").clone()
    }

    /// Calls a tool that should fail and returns its message.
    pub async fn tool_error(app: &TestApp, name: &str, args: Value) -> String {
        let r = call(app, "tools/call", json!({"name": name, "arguments": args})).await;
        assert_eq!(r["isError"], true, "{name} should fail: {r}");
        r["content"][0]["text"].as_str().unwrap().to_owned()
    }

    /// The spaces Work (with a Launch topic) and Personal, two labels and a
    /// few tasks.
    pub async fn seed(app: &TestApp) {
        let post = |uri: &'static str, body: Value| async move {
            let (status, out) = app
                .request_with(Method::POST, uri, Some(body), &crate::mcp::test::ME)
                .await;
            assert_eq!(status, StatusCode::CREATED, "{out}");
        };
        post(
            "/api/v2/spaces",
            json!({"id": "w", "name": "Work", "state": "active", "position": "a"}),
        )
        .await;
        post(
            "/api/v2/spaces",
            json!({"id": "p", "name": "Personal", "state": "active", "position": "b"}),
        )
        .await;
        post(
            "/api/v2/labels",
            json!({"id": "bug", "name": "bug", "color": "#ff0000"}),
        )
        .await;
        post(
            "/api/v2/labels",
            json!({"id": "errand", "name": "errand", "color": "#00ff00"}),
        )
        .await;
        post(
            "/api/v2/topics",
            json!({"id": "launch", "name": "Launch", "status": "active", "spaces": ["w"]}),
        )
        .await;
        post("/api/v2/tasks", json!({"id": "a", "title": "Fix login bug", "priority": 1, "labels": ["bug"], "topic_id": "launch"})).await;
        post("/api/v2/tasks", json!({"id": "b", "title": "Write launch post", "status": "done", "topic_id": "launch"})).await;
        post("/api/v2/tasks", json!({"id": "c", "spaces": ["p"], "title": "Buy groceries", "due": "2026-12-07", "labels": ["errand"]})).await;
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
        let app = TestApp::with_proxy().await;
        let (status, _) = app
            .post("/mcp", json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}))
            .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        // A read-only token may still POST here; the tools that write refuse it.
        let read = [
            ("x-auth-user", "Nikhil"),
            ("x-auth-via", "token"),
            ("x-auth-agent", "n8n"),
            ("x-auth-scope", "read"),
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
