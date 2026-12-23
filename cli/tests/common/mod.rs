//! Runs the real slate server on a local port, behind a stand-in for a login
//! proxy that turns `Authorization: Bearer <token>` into identity headers,
//! then runs the built `slate` binary against it.

#![allow(dead_code)]

use std::cell::RefCell;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use axum::extract::Request;
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use serde_json::Value;
use slate_server::auth::{Auth, IdentityHeaders, Owner, PROXY_SECRET_HEADER, ProxySecrets};
use slate_server::{db::Db, engine::Engine, files::Files};

pub const TOKEN: &str = "tsr_good";
pub const READ_TOKEN: &str = "tsr_read";
const PROXY_SECRET: &str = "cli-test-secret-0123456789abcdef0123456789";

/// What a login proxy does: drop the client's own identity headers, then
/// let a known token through with its own and the proxy secret.
async fn fake_proxy(mut req: Request, next: Next) -> Response {
    let headers = req.headers_mut();
    for name in ["x-auth-user", "x-auth-via", "x-auth-agent", "x-auth-scope"] {
        headers.remove(name);
    }
    let token = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::to_owned);
    let (name, scope) = match token.as_deref() {
        Some(TOKEN) => ("test-cli", "read-write"),
        Some(READ_TOKEN) => ("test-read", "read"),
        _ => return StatusCode::UNAUTHORIZED.into_response(),
    };
    for (k, v) in [
        ("x-auth-user", "Nikhil"),
        ("x-auth-via", "token"),
        ("x-auth-agent", name),
        ("x-auth-scope", scope),
        (PROXY_SECRET_HEADER, PROXY_SECRET),
    ] {
        headers.insert(k, v.parse().unwrap());
    }
    next.run(req).await
}

pub struct Server {
    pub url: String,
    pub config: tempfile::TempDir,
    /// Where the server keeps its files.
    _files: tempfile::TempDir,
    /// The tasks' short ids, in the order they were made.
    ids: RefCell<Vec<String>>,
    _rt: tokio::runtime::Runtime,
}

impl Server {
    pub fn start() -> Self {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let (listener, app) = rt.block_on(async {
            let engine = Engine::open(Db::open_in_memory().unwrap()).await.unwrap();
            let auth = Auth::Proxy {
                secrets: ProxySecrets::new(vec![PROXY_SECRET.into()]).unwrap(),
                owner: Owner::new("Nikhil").unwrap(),
                headers: IdentityHeaders::new(
                    "X-Auth-User",
                    Some("X-Auth-Agent"),
                    Some("X-Auth-Scope"),
                )
                .unwrap(),
            };
            let files = Files::in_folder(folder.path()).unwrap();
            let app = slate_server::app(engine, auth)
                .layer(axum::Extension(files))
                .layer(middleware::from_fn(fake_proxy));
            (
                tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap(),
                app,
            )
        });
        let url = format!("http://{}", listener.local_addr().unwrap());
        rt.spawn(async move { axum::serve(listener, app).await.unwrap() });
        Server {
            url,
            config: tempfile::tempdir().unwrap(),
            _files: folder,
            ids: RefCell::default(),
            _rt: rt,
        }
    }

    /// A Wi-Fi sign-in page in place of slate: 200 and HTML for everything.
    pub fn web_page() -> Self {
        Self::fake(|| async { axum::response::Html("<html>Sign in to the Wi-Fi</html>") })
    }

    /// A slate from before /api/v2, which knows none of its paths.
    pub fn older() -> Self {
        Self::fake(|| async {
            let error = serde_json::json!({"code": "not_found", "message": "no such endpoint"});
            let body = axum::Json(serde_json::json!({ "error": error }));
            (StatusCode::NOT_FOUND, body)
        })
    }

    fn fake<H: axum::handler::Handler<T, ()>, T: 'static>(answer: H) -> Self {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let listener = rt
            .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
            .unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let app = axum::Router::new().fallback(answer);
        rt.spawn(async move { axum::serve(listener, app).await.unwrap() });
        Server {
            url,
            config: tempfile::tempdir().unwrap(),
            _files: folder,
            ids: RefCell::default(),
            _rt: rt,
        }
    }

    /// Starts a server with nothing in it.
    pub fn new() -> Self {
        Self::start()
    }

    /// Makes a space: a topic needs one.
    pub fn space(&self, id: &str, name: &str) {
        self.api(
            "POST",
            "/api/v2/spaces",
            Some(serde_json::json!({"id": id, "name": name})),
        );
    }

    /// Makes a task, planned for 30 minutes on Jan 2 2030 unless `fields`
    /// says otherwise. A subtask or closed work isn't given a plan.
    pub fn task(&self, mut fields: Value) -> Value {
        let closed = matches!(fields["status"].as_str(), Some("done" | "canceled"));
        if !closed && fields["parent_id"].is_null() {
            for (k, v) in [("estimate", 30.into()), ("do_on", "2030-01-02".into())] {
                if fields[k].is_null() {
                    fields[k] = v;
                }
            }
        }
        self.api("POST", "/api/v2/tasks", Some(fields))
    }

    /// Makes an open task with no plan, as ones from before plans are:
    /// closed first, since only then can it be made, then put in Backlog.
    pub fn unplanned(&self, mut fields: Value) -> Value {
        fields["status"] = "done".into();
        let made = self.task(fields);
        let path = format!("/api/v2/tasks/{}", made["id"].as_str().unwrap());
        self.api(
            "PATCH",
            &path,
            Some(serde_json::json!({"status": "backlog"})),
        )
    }

    /// Calls the API directly, as a signed-in token.
    pub fn api(&self, method: &str, path: &str, body: Option<Value>) -> Value {
        self.learn_ids();
        let body = body.map(|b| serde_json::from_str(&self.real(&b.to_string())).unwrap());
        let (ok, text) = self.raw(method, &self.real(path), body);
        self.learn_ids();
        assert!(ok, "{method} {path}: {text}");
        serde_json::from_str(&self.plain(&text)).unwrap_or(Value::Null)
    }

    fn raw(&self, method: &str, path: &str, body: Option<Value>) -> (bool, String) {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .proxy(None)
            .build()
            .into();
        let req = ureq::http::Request::builder()
            .method(method)
            .uri(format!("{}{path}", self.url))
            .header("authorization", format!("Bearer {TOKEN}"))
            .header("content-type", "application/json");
        let mut res = agent
            .run(
                req.body(body.map(|b| b.to_string()).unwrap_or_default())
                    .unwrap(),
            )
            .unwrap();
        let text = res.body_mut().read_to_string().unwrap();
        (res.status().is_success(), text)
    }

    /// Short ids are random, so tests call the first task made task-001, the
    /// next task-002 and so on: just as long, so columns still line up. They
    /// can be typed that way, and that's how they come back.
    fn learn_ids(&self) {
        let all = "/api/v2/tasks?notes=include&archived=include&sort=created";
        let (_, text) = self.raw("GET", all, None);
        let found: Value = serde_json::from_str(&text).unwrap_or_default();
        let mut ids = self.ids.borrow_mut();
        for t in found["tasks"].as_array().into_iter().flatten().rev() {
            let id = t["short_id"].as_str().unwrap().to_owned();
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }

    /// `text` with task-001 as the real short id.
    fn real(&self, text: &str) -> String {
        let mut text = text.to_owned();
        for (n, id) in self.ids.borrow().iter().enumerate() {
            text = text.replace(&format!("task-{:03}", n + 1), id);
        }
        text
    }

    /// `text` with each real short id as task-001 and so on.
    fn plain(&self, text: &str) -> String {
        let mut text = text.to_owned();
        for (n, id) in self.ids.borrow().iter().enumerate() {
            text = text.replace(id, &format!("task-{:03}", n + 1));
        }
        text
    }

    /// The real short id of the nth task made, counted from 1.
    pub fn short_id(&self, n: usize) -> String {
        self.learn_ids();
        self.ids.borrow()[n - 1].clone()
    }

    /// `slate` with a fresh config folder and the server's address, signed in.
    pub fn slate(&self, args: &[&str]) -> Run {
        self.slate_with(args, &[("SLATE_TOKEN", TOKEN)], None)
    }

    pub fn slate_with(&self, args: &[&str], env: &[(&str, &str)], stdin: Option<&str>) -> Run {
        self.learn_ids();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_slate"));
        cmd.args(args.iter().map(|a| self.real(a)))
            .env_clear()
            .env("SLATE_CONFIG_DIR", self.config.path())
            .env("SLATE_URL", &self.url)
            .env("NO_COLOR", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Ok(path) = std::env::var("PATH") {
            cmd.env("PATH", path);
        }
        for (k, v) in env {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().unwrap();
        {
            use std::io::Write;
            let mut sin = child.stdin.take().unwrap();
            if let Some(s) = stdin {
                // A command that stops before it reads closes the pipe first.
                match sin.write_all(self.real(s).as_bytes()) {
                    Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => {}
                    wrote => wrote.unwrap(),
                }
            }
        }
        let mut out = child.wait_with_output().unwrap();
        self.learn_ids();
        for said in [&mut out.stdout, &mut out.stderr] {
            *said = self.plain(&String::from_utf8_lossy(said)).into_bytes();
        }
        Run(out)
    }

    pub fn config_file(&self) -> std::path::PathBuf {
        self.config.path().join("config.json")
    }
}

pub struct Run(pub Output);

impl Run {
    pub fn code(&self) -> i32 {
        self.0.status.code().unwrap_or(-1)
    }

    pub fn stdout(&self) -> String {
        String::from_utf8_lossy(&self.0.stdout).into_owned()
    }

    pub fn stderr(&self) -> String {
        String::from_utf8_lossy(&self.0.stderr).into_owned()
    }

    /// Asserts it worked and returns stdout.
    pub fn ok(&self) -> String {
        assert_eq!(
            self.code(),
            0,
            "stdout: {}\nstderr: {}",
            self.stdout(),
            self.stderr()
        );
        self.stdout()
    }

    /// Asserts it worked and parses stdout as JSON.
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.ok()).unwrap_or_else(|e| panic!("{e}: {}", self.stdout()))
    }
}

pub fn exists(p: &Path) -> bool {
    p.exists()
}
