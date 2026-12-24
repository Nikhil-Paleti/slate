//! slate server library: the HTTP app and everything behind it.

pub mod activity;
pub mod agent_log;
pub mod archive;
pub mod auth;
pub mod canvas;
pub mod checklist;
pub mod closing;
pub mod db;
pub mod defaults;
pub mod duration;
pub mod engine;
pub mod error;
pub mod files;
pub mod habits;
pub mod hlc;
pub mod ids;
pub mod links;
pub mod mcp;
pub mod model;
pub mod moves;
pub mod note_move;
mod old_spaces;
pub mod old_writes;
pub mod order;
pub mod plan;
pub mod purge;
pub mod repeats;
pub mod resolve;
pub mod rest;
pub mod review;
pub mod rules;
pub mod same_site;
pub mod search;
pub mod space_items;
pub mod space_moves;
pub mod spaces;
mod subtask_move;
pub mod sync;
pub mod task_home;
#[cfg(test)]
pub(crate) mod testutil;
pub mod timer;
pub mod web;

use axum::extract::{Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get};
use axum::{Json, Router};
use serde_json::json;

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
        .route("/api/config", get(web::config))
        .route("/api/{*rest}", any(old_client))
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
        .layer(axum::middleware::from_fn(locked_down))
}

/// Every path from before `/api/v2`: a tab or a command older than this
/// slate is told what to do, before anything it sent is read. A tab keeps
/// what it hasn't sent, and the app it reloads into sends it.
async fn old_client(req: Request) -> error::ApiError {
    let path = req.uri().path();
    error::ApiError::OldClient(match path.strip_prefix("/api/") {
        Some(rest) if rest.starts_with("v2/") => {
            return error::ApiError::NotFound(format!("nothing at {path}"));
        }
        Some(rest) if rest.starts_with("sync/") => {
            "slate was updated. Reload this tab; what you did here is kept."
        }
        _ => {
            "slate was updated. Reload the tab, or update the slate command: \
             git pull && cargo install --path cli, in slate's folder"
        }
    })
}

/// Whether slate is up and its database answers. It needs no login, so it
/// says nothing else: not the version, not the schema (both are in the
/// startup log).
async fn healthz(State(engine): State<Engine>) -> Response {
    match engine.db.call(|c| Ok(db::schema_version(c)?)).await {
        Ok(_) => Json(json!({ "ok": true })).into_response(),
        Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "ok": false })),
        )
            .into_response(),
    }
}

/// Headers every answer gets, refusals from the proxy gate included. Data
/// (`/api`, `/mcp`, `/healthz`) and any answer without cache rules of its own
/// is never kept by a browser or a cache in between, so signing out leaves
/// none of it behind; the web app's files keep their own cache rules and
/// content policy (see [`web`]). Everything else may load and run nothing.
async fn locked_down(req: Request, next: Next) -> Response {
    let path = req.uri().path();
    let under = |root: &str| {
        path.strip_prefix(root)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    let data = under("/api") || under("/mcp") || path == "/healthz";
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    if data {
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    } else {
        h.entry(header::CACHE_CONTROL)
            .or_insert(HeaderValue::from_static("no-store"));
    }
    h.entry(header::CONTENT_SECURITY_POLICY)
        .or_insert(HeaderValue::from_static(
            "default-src 'none'; frame-ancestors 'none'",
        ));
    h.entry(header::X_CONTENT_TYPE_OPTIONS)
        .or_insert(HeaderValue::from_static("nosniff"));
    h.entry(header::REFERRER_POLICY)
        .or_insert(HeaderValue::from_static("no-referrer"));
    h.entry(header::X_FRAME_OPTIONS)
        .or_insert(HeaderValue::from_static("DENY"));
    res
}

#[cfg(test)]
mod tests {
    use crate::testutil::TestApp;
    use axum::http::{Method, StatusCode};
    use serde_json::json;

    #[tokio::test]
    async fn old_paths_say_to_update_and_save_nothing() {
        let app = TestApp::new().await;
        let push = json!({"client_id": "mac", "changes": [
            {"entity": "interest", "id": "a", "field": "name", "value": "Rust",
             "hlc": crate::testutil::hlc_at(1, "mac")}]});
        let (status, out) = app.post("/api/sync/push", push).await;
        assert_eq!(status, StatusCode::UPGRADE_REQUIRED);
        assert_eq!(out["error"]["code"], "old_client");
        let message = out["error"]["message"].as_str().unwrap();
        assert!(message.contains("Reload this tab"), "{message}");
        for (method, path) in [
            (Method::GET, "/api/sync/pull?since=0"),
            (Method::GET, "/api/tasks"),
            (Method::PATCH, "/api/tasks/PER-12"),
            (Method::DELETE, "/api/spaces/w"),
        ] {
            let (status, out) = app.request(method, path, None).await;
            assert_eq!(status, StatusCode::UPGRADE_REQUIRED, "{path}: {out}");
        }
        let (_, pull) = app.get("/api/v2/sync/pull?since=0").await;
        assert_eq!(pull["changes"], json!([]));
        let (status, _) = app.get("/api/v2/interests").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn healthz_says_only_ok() {
        let (status, body) = TestApp::new().await.get("/healthz").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, serde_json::json!({"ok": true}));
    }

    #[tokio::test]
    async fn data_is_never_cached_and_every_answer_is_locked_down() {
        use axum::body::Body;
        use axum::http::Request;
        use tower::ServiceExt;
        let app = TestApp::new().await;
        for (path, no_store) in [
            ("/api/v2/spaces", true),
            ("/api/v2/nope", true),
            ("/healthz", true),
            ("/mcp", true),
            ("/", false),
        ] {
            let req = Request::get(path).body(Body::empty()).unwrap();
            let res = app.router.clone().oneshot(req).await.unwrap();
            // Without a built web app, `/` is a "not built" page, which is
            // never cached either.
            let no_store = no_store || res.status() != axum::http::StatusCode::OK;
            let h = res.headers();
            let cache = h.get("cache-control").map(|v| v.to_str().unwrap());
            assert_eq!(cache == Some("no-store"), no_store, "{path}: {cache:?}");
            assert_eq!(h["x-content-type-options"], "nosniff", "{path}");
            assert_eq!(h["referrer-policy"], "no-referrer", "{path}");
            assert_eq!(h["x-frame-options"], "DENY", "{path}");
            if path != "/" {
                assert_eq!(
                    h["content-security-policy"], "default-src 'none'; frame-ancestors 'none'",
                    "{path}"
                );
            }
        }
    }

    #[tokio::test]
    async fn refusals_without_the_proxy_secret_are_locked_down_too() {
        use axum::body::Body;
        use axum::http::Request;
        use tower::ServiceExt;
        let app = TestApp::with_proxy_raw().await;
        for path in ["/", "/api/v2/spaces"] {
            let req = Request::get(path).body(Body::empty()).unwrap();
            let res = app.router.clone().oneshot(req).await.unwrap();
            assert!(res.status().is_client_error(), "{path}");
            let h = res.headers();
            assert_eq!(h["cache-control"], "no-store", "{path}");
            assert_eq!(h["x-content-type-options"], "nosniff", "{path}");
            assert_eq!(h["x-frame-options"], "DENY", "{path}");
            assert_eq!(
                h["content-security-policy"], "default-src 'none'; frame-ancestors 'none'",
                "{path}"
            );
        }
    }
}
