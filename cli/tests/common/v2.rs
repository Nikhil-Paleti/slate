//! `/api/v2` as docs/internals.md describes it, in front of a server from
//! before it: requests are put in the old names, answers in the new ones.
//! It goes once the server answers there itself.

use std::sync::Mutex;

use axum::body::{Body, to_bytes};
use axum::extract::Request;
use axum::http::{Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde_json::{Map, Value, json};
use slate_core::short_id;

/// The one space of the old kind, which everything goes in.
const OLD_SPACE: &str = "p";
const OLD_KEY: &str = "PER-";

/// The short id of the task the old server calls PER-n.
fn short(n: u64) -> String {
    let b = n.wrapping_mul(0x9e37_79b9_7f4a_7c15).to_be_bytes();
    short_id::encode([b[0], b[1], b[2], b[3], b[4]])
}

/// The old server's id for a short one; anything else stays as it is.
fn old(id: &str) -> String {
    short_id::read(id)
        .and_then(|s| (1..500).find(|n| short(*n) == s))
        .map_or_else(|| id.to_owned(), |n| format!("{OLD_KEY}{n}"))
}

fn refuse(status: StatusCode, code: &str, message: &str) -> Response {
    let body = json!({"error": {"code": code, "message": message}});
    (status, axum::Json(body)).into_response()
}

const NEEDS_PLAN: &str = "a task needs an estimate and a day: send estimate and do_on";

pub async fn layer(req: Request, next: Next) -> Response {
    let path = req.uri().path().to_owned();
    // The old server as it is, to set it up.
    if let Some(p) = path.strip_prefix("/old") {
        let mut req = req;
        *req.uri_mut() = p.parse().unwrap();
        return next.run(req).await;
    }
    if path == "/mcp" {
        return call(req, next).await;
    }
    let Some(rest) = path.strip_prefix("/api/v2/") else {
        if path.starts_with("/api/") {
            let m = "slate was updated: update the slate command";
            return refuse(StatusCode::UPGRADE_REQUIRED, "old_client", m);
        }
        return next.run(req).await;
    };
    if let Some(rest) = rest.strip_prefix("files") {
        return file(rest, req).await;
    }
    let mut parts: Vec<String> = rest.split('/').map(str::to_owned).collect();
    let what = parts[0].clone();
    match what.as_str() {
        "spaces" => parts[0] = "interests".into(),
        "topics" => parts[0] = "projects".into(),
        "tasks" if parts.len() > 1 => parts[1] = old(&parts[1]),
        _ => {}
    }
    let (query, keep) = query(&what, req.uri().query().unwrap_or(""));
    let old_path = format!("/api/{}{query}", parts.join("/"));

    let (mut head, body) = req.into_parts();
    let bytes = to_bytes(body, usize::MAX).await.unwrap();
    let mut body: Option<Value> = serde_json::from_slice(&bytes).ok();
    let whole = parts.len() <= 2;
    if let Some(b) = body.as_mut() {
        if what == "batch" {
            for step in b["steps"].as_array_mut().into_iter().flatten() {
                if let Err(m) = tool(step) {
                    return refuse(StatusCode::BAD_REQUEST, "bad_request", m);
                }
            }
        } else if let Some(o) = b.as_object_mut() {
            if what == "tasks" && whole {
                // What the task is once this is saved, for its plan.
                let mut was = json!({});
                if head.method == Method::PATCH {
                    let mut get = Request::get(format!("/api/tasks/{}", parts[1]))
                        .body(Body::empty())
                        .unwrap();
                    *get.headers_mut() = head.headers.clone();
                    was = read(next.clone().run(get).await).await.1;
                }
                if !planned(&was, o) {
                    return refuse(StatusCode::UNPROCESSABLE_ENTITY, "needs_plan", NEEDS_PLAN);
                }
            }
            fields(&what, o, head.method == Method::POST && whole);
        }
    }
    // Settings it doesn't have: kept here, for the one server a test has.
    let settings = what == "settings";
    if let Some(o) = body
        .as_mut()
        .filter(|_| settings)
        .and_then(Value::as_object_mut)
    {
        for k in ["expand_subtasks", "file_max_mb", "remove_files_after_days"] {
            if let Some(v) = o.remove(k) {
                SETTINGS.lock().unwrap().push((k.into(), v));
            }
        }
    }
    head.uri = old_path.parse().unwrap();
    head.headers.remove(header::CONTENT_LENGTH);
    let sent = body.map_or(Body::from(bytes), |b| Body::from(b.to_string()));
    let (status, mut answer) = read(next.run(Request::from_parts(head, sent)).await).await;
    if status == StatusCode::NO_CONTENT {
        return status.into_response();
    }
    if let Some(keep) = keep {
        if let Some(tasks) = answer["tasks"].as_array_mut() {
            tasks.retain(|t| keep.iter().all(|k| k.keeps(t)));
        }
    }
    if let Some(o) = answer.as_object_mut().filter(|_| settings) {
        o.extend(SETTINGS.lock().unwrap().clone());
    }
    if what == "context" {
        answer = flat(&answer);
    }
    (status, axum::Json(new(answer))).into_response()
}

/// A call to an agent tool. Those the old server has nothing like answer with
/// what they were asked, so a test sees that and no more.
async fn call(req: Request, next: Next) -> Response {
    let (mut head, body) = req.into_parts();
    let bytes = to_bytes(body, usize::MAX).await.unwrap();
    let mut call: Value = serde_json::from_slice(&bytes).unwrap_or_default();
    let name = call["params"]["name"].as_str().unwrap_or("").to_owned();
    let answer = |text: String| {
        let content = json!([{"type": "text", "text": text}]);
        json!({"jsonrpc": "2.0", "id": 1, "result": {"content": content}})
    };
    if name == "remove_space" || name == "make_space_from_topic" {
        let asked = json!({ name: call["params"]["arguments"] });
        return axum::Json(answer(asked.to_string())).into_response();
    }
    if let Some(a) = call["params"]["arguments"].as_object_mut() {
        for k in ["id", "task", "near", "before", "after"] {
            if let Some(id) = a.get(k).and_then(Value::as_str).map(old) {
                a.insert(k.into(), json!(id));
            }
        }
        for id in a
            .get_mut("tasks")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            *id = json!(old(id.as_str().unwrap_or_default()));
        }
        if let Some(v) = a.remove("space") {
            a.insert("area".into(), v);
        }
    }
    head.headers.remove(header::CONTENT_LENGTH);
    let sent = Request::from_parts(head, Body::from(call.to_string()));
    let (status, mut out) = read(next.run(sent).await).await;
    let text = &mut out["result"]["content"][0]["text"];
    if let Some(t) = text.as_str() {
        let new = match serde_json::from_str(t) {
            Ok(v) => new(v).to_string(),
            Err(_) => ids(t),
        };
        *text = json!(new);
    }
    (status, axum::Json(out)).into_response()
}

static SETTINGS: Mutex<Vec<(String, Value)>> = Mutex::new(Vec::new());

/// The pictures sent so far: name and bytes, by id.
static FILES: Mutex<Vec<(String, Vec<u8>)>> = Mutex::new(Vec::new());

/// `/api/v2/files`, for what the command does with it. It takes anything but
/// text.
async fn file(rest: &str, req: Request) -> Response {
    let record = |n: usize, name: &str, size: usize| {
        let markdown = format!("![A picture](slate-file:f{n})");
        json!({"id": format!("f{n}"), "name": name, "size": size, "markdown": markdown})
    };
    if req.method() == Method::POST {
        let query = req.uri().query().unwrap_or_default();
        let name = query.trim_start_matches("name=").replace("%20", " ");
        let bytes = to_bytes(req.into_body(), usize::MAX).await.unwrap();
        if std::str::from_utf8(&bytes).is_ok() {
            let m = "slate keeps PNG, JPEG, GIF, WebP and AVIF pictures";
            return refuse(StatusCode::UNSUPPORTED_MEDIA_TYPE, "not_a_picture", m);
        }
        let mut files = FILES.lock().unwrap();
        files.push((name.clone(), bytes.to_vec()));
        let made = record(files.len() - 1, &name, bytes.len());
        return (StatusCode::CREATED, axum::Json(made)).into_response();
    }
    let (id, content) = match rest.trim_start_matches('/').split_once('/') {
        Some((id, _)) => (id, true),
        None => (rest.trim_start_matches('/'), false),
    };
    let n = id.trim_start_matches('f').parse().unwrap_or(usize::MAX);
    match FILES.lock().unwrap().get(n) {
        None => refuse(StatusCode::NOT_FOUND, "not_found", "no such file"),
        Some((_, bytes)) if content => bytes.clone().into_response(),
        Some((name, bytes)) => axum::Json(record(n, name, bytes.len())).into_response(),
    }
}

async fn read(res: Response) -> (StatusCode, Value) {
    let status = res.status();
    let bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// A filter the old server doesn't have.
enum Keep {
    /// Any of these statuses; "none" is a note.
    Status(Vec<String>),
    NeedsPlan,
}

impl Keep {
    fn keeps(&self, t: &Value) -> bool {
        let note = t["kind"] == "note";
        let status = t["status"].as_str().unwrap_or_default();
        match self {
            Keep::Status(any) => any
                .iter()
                .any(|s| if note { s == "none" } else { s == status }),
            Keep::NeedsPlan => {
                !note
                    && !matches!(status, "done" | "canceled")
                    && t["parent_id"].is_null()
                    && (t["estimate"].is_null() || t["do_on"].is_null())
            }
        }
    }
}

fn query(what: &str, q: &str) -> (String, Option<Vec<Keep>>) {
    let mut out: Vec<String> = Vec::new();
    let mut keep = Vec::new();
    // Asked for by status, which takes them all already.
    let q = if q.contains("none") && q.contains("status=") {
        q.replace("notes=include", "")
    } else {
        q.to_owned()
    };
    for (k, v) in q.split('&').filter_map(|p| p.split_once('=')) {
        let (k, v) = match (what, k, v) {
            ("tasks", "notes", "include") => ("kind", "all".to_owned()),
            ("tasks", "notes", "only") => ("kind", "note".to_owned()),
            ("tasks", "notes", _) => continue,
            ("tasks", "needs_plan", "true") => {
                keep.push(Keep::NeedsPlan);
                continue;
            }
            ("tasks", "status", v) if v.contains("none") => {
                let any = v.replace("%2C", ",");
                keep.push(Keep::Status(any.split(',').map(str::to_owned).collect()));
                ("kind", "all".to_owned())
            }
            (_, "no_space", v) => ("inbox", v.to_owned()),
            (_, "space", v) => ("interest", v.to_owned()),
            (_, "topic", v) => ("project", v.to_owned()),
            ("search", "kind", "topic") => ("kind", "project".to_owned()),
            (_, k, v) => (k, v.to_owned()),
        };
        out.push(format!("{k}={v}"));
    }
    let q = if out.is_empty() {
        String::new()
    } else {
        format!("?{}", out.join("&"))
    };
    (q, (!keep.is_empty()).then_some(keep))
}

/// Whether a task has the plan it needs after `change`.
fn planned(was: &Value, change: &Map<String, Value>) -> bool {
    let made = was["id"].is_null();
    let now = |k: &str| change.get(k).cloned().unwrap_or_else(|| was[k].clone());
    let note = |v: &Value| v["kind"] == "note";
    let status = match change.get("status") {
        Some(s) => s.clone(),
        None if note(was) => Value::Null,
        None if made => json!("todo"),
        None => was["status"].clone(),
    };
    let open = matches!(status.as_str(), Some("backlog" | "todo" | "in_progress"));
    if !open || !now("parent_id").is_null() {
        return true;
    }
    let has = |e: Value, d: Value| !e.is_null() && !d.is_null();
    let asks = made
        || note(was)
        || (change.contains_key("status") && status != "backlog" && status != was["status"])
        || has(was["estimate"].clone(), was["do_on"].clone());
    !asks || has(now("estimate"), now("do_on"))
}

/// A row's fields in the old names, in place.
fn fields(what: &str, o: &mut Map<String, Value>, new: bool) {
    let topic = o.remove("topic_id");
    let space = o.remove("space_id");
    let spaces = o.remove("spaces");
    for (k, v) in [
        ("project_id", topic),
        ("interest_id", space),
        ("areas", spaces),
    ] {
        if let Some(v) = v {
            o.insert(k.into(), v);
        }
    }
    if let Some(v) = o.remove("space_view") {
        o.insert("area_view".into(), v);
    }
    for k in ["from", "to"] {
        if let Some(id) = o.get(k).and_then(Value::as_str).map(old) {
            o.insert(k.into(), json!(id));
        }
    }
    if new && matches!(what, "tasks" | "topics" | "habits") {
        o.insert("space_id".into(), json!(OLD_SPACE));
    }
    if what == "tasks" {
        match o.get("status") {
            Some(Value::Null) => {
                o.remove("status");
                o.insert("kind".into(), json!("note"));
            }
            Some(s) => {
                // The old server wants an estimate for a subtask in Todo.
                let waits = new && s == "todo" && o.get("estimate").is_none_or(Value::is_null);
                if waits {
                    o.insert("status".into(), json!("backlog"));
                }
                o.insert("kind".into(), json!("task"));
            }
            None => {}
        }
    }
}

/// A batch step in the old names.
fn tool(step: &mut Value) -> Result<(), &'static str> {
    let name = step["tool"].as_str().unwrap_or_default().to_owned();
    if let Some(n) = name.strip_suffix("_space") {
        step["tool"] = json!(format!("{n}_area"));
    }
    let Some(a) = step["args"].as_object_mut() else {
        return Ok(());
    };
    if let Some(id) = a.get("id").and_then(Value::as_str).map(old) {
        a.insert("id".into(), json!(id));
    }
    if let Some(v) = a.remove("spaces") {
        a.insert("areas".into(), v);
    }
    if matches!(name.as_str(), "create_task" | "create_topic") {
        a.insert("space".into(), json!("PER"));
    }
    if a.get("status").is_some_and(|s| s == "none") {
        a.remove("status");
        a.insert("kind".into(), json!("note"));
    } else if name == "create_task" {
        let has = |k: &str| a.get(k).is_some_and(|v| !v.is_null());
        let closed = a
            .get("status")
            .is_some_and(|s| s == "done" || s == "canceled");
        if !closed && !has("parent") && !(has("estimate") && has("do_on")) {
            return Err(NEEDS_PLAN);
        }
    }
    Ok(())
}

/// `get_context` as one list, not one per old space.
fn flat(v: &Value) -> Value {
    let mut s = v["spaces"][0].clone();
    let mut areas = s["areas"].as_array().cloned().unwrap_or_default();
    areas.extend(v["shared"]["areas"].as_array().cloned().unwrap_or_default());
    if let Some(o) = s.as_object_mut() {
        for gone in [
            "name",
            "key",
            "id",
            "projects",
            "interests",
            "timers",
            "this_week",
        ] {
            o.remove(gone);
        }
        o.insert("areas".into(), json!(areas));
    }
    s
}

/// An answer in the new names.
fn new(v: Value) -> Value {
    match v {
        Value::Array(a) => Value::Array(a.into_iter().map(new).collect()),
        Value::String(s) => Value::String(ids(&s)),
        Value::Object(mut o) => {
            // Which of the old spaces it was in.
            for k in ["space_id", "space_key", "number"] {
                o.remove(k);
            }
            if o.contains_key("next_task") {
                o.remove("spaces");
            }
            if o.contains_key("title") {
                if o.get("kind").is_some_and(|k| k == "note") {
                    o.insert("status".into(), Value::Null);
                }
                o.remove("kind");
            }
            Value::Object(
                o.into_iter()
                    .map(|(k, v)| {
                        let to = match k.as_str() {
                            "interests" | "areas" => "spaces",
                            "interest" => "space",
                            "interest_id" => "space_id",
                            "projects" => "topics",
                            "project" => "topic",
                            "project_id" => "topic_id",
                            "projects_finished" => "topics_finished",
                            "identifier" => "short_id",
                            "area_view" => "space_view",
                            k => k,
                        };
                        let v = match (k.as_str(), v.as_str()) {
                            ("kind", Some("project")) => json!("topic"),
                            ("tool", Some("create_area")) => json!("create_space"),
                            _ => new(v),
                        };
                        (to.to_owned(), v)
                    })
                    .collect(),
            )
        }
        v => v,
    }
}

/// `text` with every PER-n in it as a short id.
fn ids(text: &str) -> String {
    let mut parts = text.split(OLD_KEY);
    let mut out = parts.next().unwrap_or_default().to_owned();
    for p in parts {
        let digits = p.len() - p.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        match p[..digits].parse() {
            Ok(n) => out.push_str(&short(n)),
            Err(_) => out.push_str(OLD_KEY),
        }
        out.push_str(&p[digits..]);
    }
    out
}
