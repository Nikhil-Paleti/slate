//! Helpers for HTTP tests.

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;

use crate::auth::{Auth, IdentityHeaders, Owner, PROXY_SECRET_HEADER, ProxySecrets};
use crate::db::Db;
use crate::engine::Engine;
use crate::hlc::{self, Hlc};

/// The identity headers tests send, as a login proxy would set them.
pub fn headers() -> IdentityHeaders {
    IdentityHeaders::new("X-Auth-User", Some("X-Auth-Agent"), Some("X-Auth-Scope")).unwrap()
}

/// The owner every test speaks as.
pub const OWNER: &str = "Nikhil";

/// The proxy secret test servers expect.
pub const PROXY_SECRET: &str = "test-secret-0123456789abcdef0123456789abcdef";

/// The start of a PNG, 3 by 2: all that slate reads of one.
pub const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x03\0\0\0\x02\x08\x06\0\0\0";

pub struct TestApp {
    pub router: Router,
    pub engine: Engine,
}

impl TestApp {
    /// Every request is the user "dev".
    pub async fn new() -> Self {
        Self::build(Auth::Dev("dev".into())).await
    }

    /// Requests need the proxy's identity headers. Every request gets the
    /// proxy's secret, as Caddy adds it, unless the test sends its own.
    pub async fn with_proxy() -> Self {
        let mut app = Self::with_proxy_raw().await;
        app.router = app.router.layer(axum::middleware::map_request(
            |mut req: Request<Body>| async move {
                if !req.headers().contains_key(PROXY_SECRET_HEADER) {
                    req.headers_mut()
                        .insert(PROXY_SECRET_HEADER, PROXY_SECRET.parse().unwrap());
                }
                req
            },
        ));
        app
    }

    /// Like [`Self::with_proxy`], but nothing adds the proxy's secret.
    pub async fn with_proxy_raw() -> Self {
        let secrets = ProxySecrets::new(vec![PROXY_SECRET.into()]).unwrap();
        let owner = Owner::new(OWNER).unwrap();
        Self::build(Auth::Proxy {
            secrets,
            owner,
            headers: headers(),
        })
        .await
    }

    async fn build(auth: Auth) -> Self {
        Self::on(Db::open_in_memory().unwrap(), auth).await
    }

    /// A server on a given database, as after a restart or a restore.
    pub async fn on(db: Db, auth: Auth) -> Self {
        let engine = Engine::open(db).await.unwrap();
        Self {
            router: crate::app(engine.clone(), auth),
            engine,
        }
    }

    pub async fn request(
        &self,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        self.request_with(method, uri, body, &[]).await
    }

    pub async fn request_with(
        &self,
        method: Method,
        uri: &str,
        body: Option<Value>,
        headers: &[(&str, &str)],
    ) -> (StatusCode, Value) {
        let unplanned = unplanned(&method, uri, body.as_ref());
        let body = body.map(|mut b| {
            if unplanned {
                b["estimate"] = 30.into();
                b["do_on"] = "2026-12-09".into();
                b["status"] = "backlog".into();
            }
            b
        });
        let mut req = Request::builder().method(method).uri(uri);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let req = match body {
            Some(b) => req
                .header("content-type", "application/json")
                .body(Body::from(b.to_string())),
            None => req.body(Body::empty()),
        }
        .unwrap();
        let res = self.router.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let mut value = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes)
                .unwrap_or(Value::String(String::from_utf8_lossy(&bytes).into()))
        };
        if unplanned && status == StatusCode::CREATED {
            self.drop_plan(&mut value).await;
        }
        (status, value)
    }

    pub async fn get(&self, uri: &str) -> (StatusCode, Value) {
        self.request(Method::GET, uri, None).await
    }

    /// A topic in no space, as one from before every topic needed one: the
    /// API makes none, but sync still takes them.
    pub async fn loose_topic(&self, id: &str, name: &str) {
        let (id, fields) = (
            id.to_owned(),
            [("name", name.to_owned()), ("status", "active".to_owned())],
        );
        self.engine
            .write(crate::engine::Author::server(), move |w| {
                for (field, value) in fields {
                    w.set(crate::model::Entity::Topic, &id, field, value.into())?;
                }
                Ok(())
            })
            .await
            .unwrap();
    }

    /// A space to put topics in.
    pub async fn space(&self, id: &str) {
        let (status, out) = self
            .post("/api/v2/spaces", serde_json::json!({"id": id, "name": id}))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{out}");
    }

    pub async fn post(&self, uri: &str, body: Value) -> (StatusCode, Value) {
        self.request(Method::POST, uri, Some(body)).await
    }

    /// Takes the plan [`unplanned`] gave a new task off again.
    async fn drop_plan(&self, task: &mut Value) {
        let id = task["id"].as_str().unwrap().to_owned();
        self.engine
            .write(crate::engine::Author::server(), move |w| {
                for field in ["estimate", "do_on"] {
                    w.set(crate::model::Entity::Task, &id, field, Value::Null)?;
                }
                Ok(())
            })
            .await
            .unwrap();
        task["estimate"] = Value::Null;
        task["do_on"] = Value::Null;
    }
}

/// Whether `body` is a new task that says nothing of its plan. Most tests
/// aren't about that, so they get one from before tasks had to have it;
/// one that is says `estimate` or `do_on`, null or not.
fn unplanned(method: &Method, uri: &str, body: Option<&Value>) -> bool {
    let Some(body) = body.filter(|_| method == Method::POST && uri == "/api/v2/tasks") else {
        return false;
    };
    body.get("title").is_some_and(|t| t.is_string())
        && ["estimate", "do_on", "do_at"]
            .iter()
            .all(|f| body.get(f).is_none())
        && match body.get("status") {
            None => true,
            Some(s) => s == "backlog",
        }
}

/// An hlc `offset_ms` after now, from `node`, as text.
pub fn hlc_at(offset_ms: u64, node: &str) -> String {
    Hlc {
        ms: hlc::wall_ms() + offset_ms,
        counter: 0,
        node: node.into(),
    }
    .to_string()
}
