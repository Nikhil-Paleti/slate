//! slate server library: the HTTP app and everything behind it.

pub mod db;
pub mod engine;
pub mod hlc;
pub mod model;

use axum::{Json, Router, extract::State, routing::get};
use serde_json::{Value, json};

use crate::db::Db;

/// Builds the HTTP router.
pub fn app(db: Db) -> Router {
    Router::new().route("/healthz", get(healthz)).with_state(db)
}

async fn healthz(State(db): State<Db>) -> Json<Value> {
    let schema = db
        .call(|c| Ok(db::schema_version(c)?))
        .await
        .unwrap_or_default();
    Json(json!({ "ok": true, "version": env!("CARGO_PKG_VERSION"), "schema": schema }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    #[tokio::test]
    async fn healthz_reports_ok() {
        let res = app(Db::open_in_memory().unwrap())
            .oneshot(Request::get("/healthz").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = res.into_body().collect().await.unwrap().to_bytes();
        let v: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["ok"], true);
    }
}
