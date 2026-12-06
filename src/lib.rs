//! slate server library: the HTTP app and everything behind it.

pub mod db;
pub mod engine;
pub mod error;
pub mod hlc;
pub mod model;
pub mod rest;
pub mod sync;
#[cfg(test)]
pub(crate) mod testutil;

use axum::{Json, Router, extract::State, routing::get};
use serde_json::{Value, json};

use crate::engine::Engine;

/// Builds the HTTP router.
pub fn app(engine: Engine) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .merge(sync::routes())
        .merge(rest::routes())
        .with_state(engine)
}

async fn healthz(State(engine): State<Engine>) -> Json<Value> {
    let schema = engine
        .db
        .call(|c| Ok(db::schema_version(c)?))
        .await
        .unwrap_or_default();
    Json(json!({ "ok": true, "version": env!("CARGO_PKG_VERSION"), "schema": schema }))
}

#[cfg(test)]
mod tests {
    use crate::testutil::TestApp;
    use axum::http::StatusCode;

    #[tokio::test]
    async fn healthz_reports_ok() {
        let (status, body) = TestApp::new().await.get("/healthz").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["ok"], true);
        assert_eq!(body["schema"], 4);
    }
}
