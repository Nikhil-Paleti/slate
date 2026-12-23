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
pub(crate) mod interests;
mod links;
mod names;
mod order;
mod projects;
mod read;
pub(crate) mod renamed;
mod settings;
mod spaces;
mod time;
pub mod tools;
mod write;

use std::collections::HashMap;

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

/// Which spaces each agent may use: `SLATE_AGENT_SPACES`, like
/// `Claude=WRK,PER;n8n=PER;mac-cli=*`. Names are the agent names the proxy
/// sends, matched without regard to case; `*` as the keys means every space,
/// and `*` as the name covers agents not listed. Once any limit is set, an
/// agent that no entry covers sees no spaces at all, so a renamed token
/// can't slip past it. People signed in themselves always see every space.
#[derive(Clone, Debug, Default)]
pub struct AgentSpaces(HashMap<String, Option<Vec<String>>>);

impl std::str::FromStr for AgentSpaces {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let mut map = HashMap::new();
        for entry in s.split(';').map(str::trim).filter(|e| !e.is_empty()) {
            let (agent, keys) = entry
                .split_once('=')
                .ok_or_else(|| format!("{entry:?} should be agent=KEY,KEY"))?;
            let keys: Vec<String> = keys
                .split(',')
                .map(|k| k.trim().to_ascii_uppercase())
                .filter(|k| !k.is_empty())
                .collect();
            if agent.trim().is_empty() || keys.is_empty() {
                return Err(format!("{entry:?} should be agent=KEY,KEY"));
            }
            let keys = if keys.iter().any(|k| k == "*") {
                if keys.len() > 1 {
                    return Err(format!(
                        "{entry:?}: * means every space, so list nothing with it"
                    ));
                }
                None
            } else {
                Some(keys)
            };
            map.insert(agent.trim().to_lowercase(), keys);
        }
        Ok(AgentSpaces(map))
    }
}

impl AgentSpaces {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The space keys this caller is limited to, if any. An agent no entry
    /// covers gets an empty list: limited to nothing.
    pub fn for_caller(&self, caller: &Caller) -> Option<Vec<String>> {
        if caller.via != "token" || self.0.is_empty() {
            return None;
        }
        match self
            .0
            .get(&caller.token.to_lowercase())
            .or_else(|| self.0.get("*"))
        {
            Some(keys) => keys.clone(),
            None => Some(Vec::new()),
        }
    }
}

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;

/// What the server tells a model when it connects.
const INSTRUCTIONS: &str = "slate is the owner's task tracker. Tasks live in spaces \
(like Personal, key PER). Each has a short id like 7k3m9x2q, random and always 8 characters: use it in \
your calls, and call a task by its title when you talk to the owner, who doesn't see ids. An id from \
before, like PER-12, still finds its task. Start with get_context: each space with its topics, labels, habits, \
areas and work in progress. create_task refuses a near duplicate of an open task and \
names it, so you rarely need to search first. For more than one change, use batch: \
up to 50 steps in one call, all or nothing. Any task can hold a checklist (like a shopping list): add to it with \
add_checklist_items and tick items with update_checklist_item. A task can be a note (kind: note): \
something to keep on a topic or an area that isn't a step to do, like a link, an idea or a \
course. A note needs a topic or an area. Make one with create_task and kind note, find them with list_tasks and kind note, and \
flip one to a task with update_task once it becomes work. Notes take no estimate, time or \
subtasks, and task lists and counts skip them. A description can show pictures: add_file adds \
one, and get_file shows you the one behind slate-file:ID. The Inbox is every \
task in the space. A task can be in one topic and in any number of areas, or in none \
(list_tasks with no_area true); a topic is in at least one area, and its tasks are in all of the \
topic's areas. The first area is the main one: time counts there. Each topic and area has a canvas where tasks and notes sit as cards, grouped in \
frames and joined by links (link_tasks): get_canvas shows it as an outline, and place_on_canvas \
puts a card beside a related one or in a frame; you never give positions. The owner tracks time on tasks: \
log_time adds work once it's done and time_report shows where it went; slate has no timers. Log time \
only when asked. What you change is named as yours in its history, and the owner can undo \
it. Don't delete or cancel work unless asked to. The owner also keeps habits (list_habits, \
check_in): tick one only when told it was done. Areas (list_areas) are \
the things the owner keeps coming back to, like cooking or a language; any number can be active.";

async fn handle(
    State(engine): State<Engine>,
    caller: Caller,
    scopes: Option<Extension<AgentSpaces>>,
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
        "tools/call" => {
            let spaces = scopes.and_then(|Extension(s)| s.for_caller(&caller));
            tools::call(
                &engine,
                &caller,
                spaces,
                files.map(|Extension(f)| f),
                &params,
            )
            .await
        }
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

    /// Nikhil, signed in himself (ignored in dev mode).
    pub const ME: [(&str, &str); 4] = [
        ("x-auth-user", "Nikhil"),
        ("x-auth-via", "session"),
        ("x-auth-agent", "-"),
        ("x-auth-scope", "read-write"),
    ];

    /// Calls a tool as an agent token and returns the tool's result.
    pub async fn tool_as(app: &TestApp, agent: &str, name: &str, args: Value) -> Value {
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

    /// The items of a by-space result (`{spaces: [{field: [...]}]}`), in
    /// space order, as one list.
    pub fn flat(out: &Value, field: &str) -> Vec<Value> {
        out["spaces"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|s| s[field].as_array().cloned().unwrap_or_default())
            .collect()
    }

    /// Calls a tool that should fail and returns its message.
    pub async fn tool_error(app: &TestApp, name: &str, args: Value) -> String {
        let r = call(app, "tools/call", json!({"name": name, "arguments": args})).await;
        assert_eq!(r["isError"], true, "{name} should fail: {r}");
        r["content"][0]["text"].as_str().unwrap().to_owned()
    }

    /// Work (WRK) with a Launch project and a bug label, Personal (PER), a
    /// shared errand label, and a few tasks.
    pub async fn seed(app: &TestApp) {
        let post = |uri: &'static str, body: Value| async move {
            let (status, out) = app
                .request_with(Method::POST, uri, Some(body), &crate::mcp::test::ME)
                .await;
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
        app.loose_topic("launch", "w", "Launch").await;
        post("/api/tasks", json!({"id": "a", "space_id": "w", "title": "Fix login bug", "priority": 1, "labels": ["bug"], "project_id": "launch"})).await;
        post("/api/tasks", json!({"id": "b", "space_id": "w", "title": "Write launch post", "status": "done", "project_id": "launch"})).await;
        post("/api/tasks", json!({"id": "c", "space_id": "p", "title": "Buy groceries", "due": "2026-12-07", "labels": ["errand"]})).await;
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
    async fn agent_spaces_parse() {
        let s: super::AgentSpaces = "Claude = wrk, PER ; n8n=PER;".parse().unwrap();
        assert_eq!(s.0["claude"], Some(vec!["WRK".into(), "PER".into()]));
        assert_eq!(s.0["n8n"], Some(vec!["PER".into()]));
        let s: super::AgentSpaces = "mac-cli=*;*=PER".parse().unwrap();
        assert_eq!(s.0["mac-cli"], None);
        assert_eq!(s.0["*"], Some(vec!["PER".into()]));
        assert!("a=*,PER".parse::<super::AgentSpaces>().is_err());
        assert!("".parse::<super::AgentSpaces>().unwrap().0.is_empty());
        assert!("Claude".parse::<super::AgentSpaces>().is_err());
        assert!("Claude=".parse::<super::AgentSpaces>().is_err());
    }

    #[tokio::test]
    async fn limited_agents_see_and_change_only_their_spaces() {
        let mut app = TestApp::with_proxy().await;
        app.router = app.router.layer(axum::Extension(
            "n8n=PER;Claude=*".parse::<super::AgentSpaces>().unwrap(),
        ));
        seed(&app).await;
        let text = |r: &Value| -> Value {
            serde_json::from_str(r["content"][0]["text"].as_str().unwrap())
                .unwrap_or_else(|_| r["content"][0]["text"].clone())
        };

        let r = tool_as(&app, "n8n", "list_spaces", json!({})).await;
        let spaces = text(&r)["spaces"].clone();
        assert_eq!(spaces.as_array().unwrap().len(), 1);
        assert_eq!(spaces[0]["key"], "PER");
        let r = tool_as(&app, "n8n", "get_context", json!({})).await;
        let spaces = text(&r)["spaces"].clone();
        assert_eq!(spaces.as_array().unwrap().len(), 1);
        assert_eq!(spaces[0]["key"], "PER");
        assert_eq!(text(&r)["shared"]["labels"], json!(["errand"]));
        let r = tool_as(&app, "n8n", "list_tasks", json!({"status": "all"})).await;
        let tasks = flat(&text(&r), "tasks");
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0]["id"], "00000003");
        assert_eq!(text(&r)["spaces"].as_array().unwrap().len(), 1, "only PER");

        for (name, args) in [
            ("list_tasks", json!({"space": "WRK"})),
            ("get_task", json!({"id": "00000001"})),
            ("update_task", json!({"id": "00000001", "title": "x"})),
            ("update_task", json!({"id": "00000003", "space": "WRK"})),
            ("create_task", json!({"space": "WRK", "title": "x"})),
            (
                "create_task",
                json!({"space": "PER", "title": "x", "parent": "00000001"}),
            ),
            ("update_topic", json!({"topic": "Launch", "status": "done"})),
            ("create_label", json!({"name": "shared"})),
            (
                "batch",
                json!({"steps": [
                    {"tool": "create_task", "args": {"space": "PER", "title": "fine"}},
                    {"tool": "create_task", "args": {"space": "WRK", "title": "x"}}
                ]}),
            ),
            (
                "batch",
                json!({"steps": [{"tool": "create_area", "args": {"name": "x"}}]}),
            ),
        ] {
            let r = tool_as(&app, "n8n", name, args.clone()).await;
            assert_eq!(r["isError"], true, "{name} {args}: {r}");
        }
        let r = tool_as(&app, "n8n", "list_tasks", json!({"query": "fine"})).await;
        assert!(
            flat(&text(&r), "tasks").is_empty(),
            "the batch saved nothing"
        );
        let r = tool_as(
            &app,
            "n8n",
            "update_task",
            json!({"id": "00000003", "status": "done"}),
        )
        .await;
        assert_eq!(r["isError"], false, "{r}");

        // Nor can it go round the limit through the REST API.
        let n8n = [
            ("x-auth-user", "Nikhil"),
            ("x-auth-via", "token"),
            ("x-auth-agent", "n8n"),
            ("x-auth-scope", "read-write"),
        ];
        let (status, _) = app
            .request_with(Method::GET, "/api/tasks", None, &n8n)
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);

        // An agent listed with * sees everything, whatever case its name is in.
        let r = tool_as(&app, "claude", "list_spaces", json!({})).await;
        assert_eq!(text(&r)["spaces"].as_array().unwrap().len(), 2);

        // An agent no entry covers sees nothing, and is kept off the REST API.
        let r = tool_as(&app, "renamed-token", "list_spaces", json!({})).await;
        assert_eq!(text(&r)["spaces"], json!([]));
        let r = tool_as(
            &app,
            "renamed-token",
            "list_tasks",
            json!({"status": "all"}),
        )
        .await;
        assert!(flat(&text(&r), "tasks").is_empty());
        let other = [
            ("x-auth-user", "Nikhil"),
            ("x-auth-via", "token"),
            ("x-auth-agent", "renamed-token"),
            ("x-auth-scope", "read-write"),
        ];
        let (status, _) = app
            .request_with(Method::GET, "/api/tasks", None, &other)
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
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
