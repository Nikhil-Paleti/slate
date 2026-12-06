//! Optional bearer token. Tailscale already limits who can reach the
//! server; a token adds a second lock, so a device on the tailnet still
//! needs it. With no token set, the API is open to whoever can connect.

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::header::AUTHORIZATION;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::error::ApiError;

#[derive(Clone)]
pub struct Token(pub Arc<str>);

/// Lets a request through only with `Authorization: Bearer <token>`.
pub async fn require(State(token): State<Token>, req: Request, next: Next) -> Response {
    let given = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "));
    match given {
        Some(given) if same(given.as_bytes(), token.0.as_bytes()) => next.run(req).await,
        _ => ApiError::Unauthorized.into_response(),
    }
}

/// Compares in time that doesn't depend on where the strings differ.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use crate::testutil::TestApp;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    async fn status(app: &TestApp, uri: &str, auth: Option<&str>) -> StatusCode {
        let mut req = Request::get(uri);
        if let Some(a) = auth {
            req = req.header("authorization", a);
        }
        let res = app
            .router
            .clone()
            .oneshot(req.body(Body::empty()).unwrap())
            .await
            .unwrap();
        res.status()
    }

    #[tokio::test]
    async fn token_guards_the_api_but_not_healthz() {
        let app = TestApp::with_token("s3cret").await;
        assert_eq!(
            status(&app, "/api/spaces", None).await,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            status(&app, "/api/spaces", Some("Bearer nope")).await,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            status(&app, "/api/sync/pull", Some("s3cret")).await,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            status(&app, "/api/spaces", Some("Bearer s3cret")).await,
            StatusCode::OK
        );
        assert_eq!(status(&app, "/healthz", None).await, StatusCode::OK);
    }

    #[tokio::test]
    async fn no_token_means_open() {
        let app = TestApp::new().await;
        assert_eq!(status(&app, "/api/spaces", None).await, StatusCode::OK);
    }

    #[test]
    fn same_compares_whole_strings() {
        assert!(super::same(b"abc", b"abc"));
        assert!(!super::same(b"abc", b"abd"));
        assert!(!super::same(b"abc", b"abcd"));
    }
}
