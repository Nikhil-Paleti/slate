//! slate server library: the HTTP app and everything behind it.

pub mod auth;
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

/// Builds the HTTP router. With a token, everything under `/api` needs
/// `Authorization: Bearer <token>`; `/healthz` stays open.
pub fn app(engine: Engine, token: Option<String>) -> Router {
    let mut api = Router::new().merge(sync::routes()).merge(rest::routes());
    if let Some(token) = token {
        let token = auth::Token(token.into());
        api = api.route_layer(axum::middleware::from_fn_with_state(token, auth::require));
    }
    Router::new()
        .route("/healthz", get(healthz))
        .merge(api)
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
