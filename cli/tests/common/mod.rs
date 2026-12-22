//! Runs the real slate server on a local port, behind a stand-in for a login
//! proxy that turns `Authorization: Bearer <token>` into identity headers,
//! then runs the built `slate` binary against it.

#![allow(dead_code)]

use std::path::Path;
use std::process::{Command, Output, Stdio};

use axum::extract::Request;
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use serde_json::Value;
use slate_server::auth::{Auth, IdentityHeaders, Owner, PROXY_SECRET_HEADER, ProxySecrets};
use slate_server::{db::Db, engine::Engine};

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
    _rt: tokio::runtime::Runtime,
}

impl Server {
    pub fn start() -> Self {
        let rt = tokio::runtime::Runtime::new().unwrap();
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
            let app = slate_server::app(engine, auth).layer(middleware::from_fn(fake_proxy));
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
            _rt: rt,
        }
    }

    /// A Wi-Fi sign-in page in place of slate: 200 and HTML for everything.
    pub fn web_page() -> Self {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let listener = rt
            .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
            .unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let app = axum::Router::new()
            .fallback(|| async { axum::response::Html("<html>Sign in to the Wi-Fi</html>") });
        rt.spawn(async move { axum::serve(listener, app).await.unwrap() });
        Server {
            url,
            config: tempfile::tempdir().unwrap(),
            _rt: rt,
        }
    }

    /// Starts the server with Work (WRK) and Personal (PER) spaces.
    pub fn with_spaces() -> Self {
        let s = Self::start();
        s.api(
            "POST",
            "/api/spaces",
            Some(serde_json::json!({"id": "w", "name": "Work", "key": "WRK", "position": "a"})),
        );
        s.api(
            "POST",
            "/api/spaces",
            Some(serde_json::json!({"id": "p", "name": "Personal", "key": "PER", "position": "b"})),
        );
        s
    }

    /// Makes an area: a topic needs one.
    pub fn area(&self, id: &str, name: &str) {
        self.api(
            "POST",
            "/api/interests",
            Some(serde_json::json!({"id": id, "name": name})),
        );
    }

    /// Calls the API directly, as a signed-in token.
    pub fn api(&self, method: &str, path: &str, body: Option<Value>) -> Value {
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
        assert!(
            res.status().is_success(),
            "{method} {path}: {} {text}",
            res.status()
        );
        serde_json::from_str(&text).unwrap_or(Value::Null)
    }

    /// `slate` with a fresh config folder and the server's address, signed in.
    pub fn slate(&self, args: &[&str]) -> Run {
        self.slate_with(args, &[("SLATE_TOKEN", TOKEN)], None)
    }

    pub fn slate_with(&self, args: &[&str], env: &[(&str, &str)], stdin: Option<&str>) -> Run {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_slate"));
        cmd.args(args)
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
                sin.write_all(s.as_bytes()).unwrap();
            }
        }
        Run(child.wait_with_output().unwrap())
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
