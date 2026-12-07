//! Helpers for HTTP tests.

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;

use crate::auth::Auth;
use crate::db::Db;
use crate::engine::Engine;
use crate::hlc::{self, Hlc};

pub struct TestApp {
    pub router: Router,
    pub engine: Engine,
}

impl TestApp {
    /// Every request is the user "dev".
    pub async fn new() -> Self {
        Self::build(Auth::Dev("dev".into())).await
    }

    /// Requests need tessera's headers.
    pub async fn with_tessera() -> Self {
        Self::build(Auth::Tessera).await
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
        let value = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes)
                .unwrap_or(Value::String(String::from_utf8_lossy(&bytes).into()))
        };
        (status, value)
    }

    pub async fn get(&self, uri: &str) -> (StatusCode, Value) {
        self.request(Method::GET, uri, None).await
    }

    pub async fn post(&self, uri: &str, body: Value) -> (StatusCode, Value) {
        self.request(Method::POST, uri, Some(body)).await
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
