//! slate server library: the HTTP app and everything behind it.

pub mod auth;
pub mod capacity;
pub mod checklist;
pub mod db;
pub mod duration;
pub mod engine;
pub mod error;
pub mod habits;
pub mod hlc;
pub mod interests;
pub mod mcp;
pub mod model;
pub mod rest;
pub mod same_site;
pub mod sync;
#[cfg(test)]
pub(crate) mod testutil;
pub mod timer;
pub mod web;

use axum::{Json, Router, extract::State, routing::get};
use serde_json::{Value, json};

use crate::engine::Engine;

/// Builds the HTTP router. Every request but `/healthz` needs the proxy's
/// secret, and everything under `/api`, and `/mcp`, also needs a caller (see
/// [`auth`]). Writes must come from slate's own pages or from programs that
/// aren't browsers (see [`same_site`]).
pub fn app(engine: Engine, auth: auth::Auth) -> Router {
    let api = Router::new()
        .merge(sync::routes())
        .merge(rest::routes())
        .merge(mcp::routes())
        .route_layer(axum::middleware::from_fn_with_state(
            auth.clone(),
            auth::identify,
        ));
    Router::new()
        .route("/healthz", get(healthz))
        .merge(api)
        .fallback(web::serve)
        .with_state(engine)
        .layer(axum::middleware::from_fn(same_site::guard))
        .layer(axum::middleware::from_fn_with_state(auth, auth::proxy_gate))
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
        assert_eq!(body["schema"], 15);
    }
}
