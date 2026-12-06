//! Who is calling. slate has no login of its own: Caddy asks tessera about
//! every request (`forward_auth`) and passes on who it is in `X-Tessera-*`
//! headers, after dropping any the client sent. Those headers only mean
//! something because slate listens on loopback, behind Caddy.

use axum::extract::{FromRequestParts, Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, Method};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::error::ApiError;

/// How the API learns who is calling.
#[derive(Clone, Debug)]
pub enum Auth {
    /// Trust tessera's headers, set by Caddy. Requests without them are refused.
    Tessera,
    /// Local development: every request is this user, no headers needed.
    Dev(String),
}

/// The caller, as tessera described them.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Caller {
    /// `X-Tessera-User`: the person.
    pub user: String,
    /// `X-Tessera-Via`: `session`, `token` or `oauth`.
    pub via: String,
    /// `X-Tessera-Token`: the token's or OAuth app's name, `-` for a session.
    pub token: String,
    /// `X-Tessera-Scope`: `read` or `read-write`.
    pub scope: String,
}

impl Caller {
    fn from_headers(h: &HeaderMap) -> Option<Self> {
        let get = |name: &str| {
            h.get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned)
        };
        Some(Caller {
            user: get("x-tessera-user")?,
            via: get("x-tessera-via")?,
            token: get("x-tessera-token").unwrap_or_else(|| "-".into()),
            scope: get("x-tessera-scope").unwrap_or_else(|| "read".into()),
        })
    }

    /// The change author slate records for this caller.
    pub fn author(&self) -> crate::engine::Author {
        crate::engine::Author {
            user: self.user.clone(),
            agent: matches!(self.via.as_str(), "token" | "oauth").then(|| self.token.clone()),
        }
    }

    pub fn can_write(&self) -> bool {
        self.scope == "read-write"
    }
}

/// Finds the caller, refuses requests without one, and refuses writes from
/// read-only tokens (tessera checks that too; this is the second lock).
pub async fn identify(State(auth): State<Auth>, mut req: Request, next: Next) -> Response {
    let caller = match &auth {
        Auth::Dev(user) => Caller {
            user: user.clone(),
            via: "dev".into(),
            token: "-".into(),
            scope: "read-write".into(),
        },
        Auth::Tessera => match Caller::from_headers(req.headers()) {
            Some(c) => c,
            None => return ApiError::Unauthorized.into_response(),
        },
    };
    // MCP sends reads as POSTs too; it refuses read-only tokens per tool.
    let reads_only = matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS)
        || req.uri().path() == "/mcp";
    if !reads_only && !caller.can_write() {
        return ApiError::Forbidden("this token is read-only".into()).into_response();
    }
    // An agent limited to some spaces gets MCP only, where the limit is kept.
    let limited = req
        .extensions()
        .get::<crate::mcp::AgentSpaces>()
        .and_then(|s| s.for_caller(&caller))
        .is_some();
    if limited && req.uri().path() != "/mcp" {
        return ApiError::Forbidden(
            "this agent is limited to some spaces, so it may only use /mcp".into(),
        )
        .into_response();
    }
    req.extensions_mut().insert(caller);
    next.run(req).await
}

/// `GET /api/me`: who slate thinks is calling, so the CLI can check a
/// token and say which one it is.
pub async fn me(caller: Caller) -> axum::Json<Caller> {
    axum::Json(caller)
}

impl<S: Send + Sync> FromRequestParts<S> for Caller {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<Caller>()
            .cloned()
            .ok_or(ApiError::Unauthorized)
    }
}

#[cfg(test)]
mod tests {
    use crate::testutil::TestApp;
    use axum::body::Body;
    use axum::http::{Method, Request, StatusCode};
    use tower::ServiceExt;

    async fn status(
        app: &TestApp,
        method: Method,
        uri: &str,
        headers: &[(&str, &str)],
    ) -> StatusCode {
        let mut req = Request::builder().method(method).uri(uri);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let req = req
            .header("content-type", "application/json")
            .body(Body::from(r#"{"name":"Work","key":"WRK"}"#))
            .unwrap();
        app.router.clone().oneshot(req).await.unwrap().status()
    }

    const ME: [(&str, &str); 4] = [
        ("x-tessera-user", "Nikhil"),
        ("x-tessera-via", "session"),
        ("x-tessera-token", "-"),
        ("x-tessera-scope", "read-write"),
    ];

    #[tokio::test]
    async fn tessera_headers_guard_the_api_but_not_healthz() {
        let app = TestApp::with_tessera().await;
        assert_eq!(
            status(&app, Method::GET, "/api/spaces", &[]).await,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            status(
                &app,
                Method::GET,
                "/api/spaces",
                &[("x-tessera-user", "Nikhil")]
            )
            .await,
            StatusCode::UNAUTHORIZED,
            "user without via"
        );
        assert_eq!(
            status(
                &app,
                Method::GET,
                "/api/spaces",
                &[("x-tessera-user", ""), ("x-tessera-via", "session")]
            )
            .await,
            StatusCode::UNAUTHORIZED,
            "empty user"
        );
        assert_eq!(
            status(&app, Method::GET, "/api/spaces", &ME).await,
            StatusCode::OK
        );
        assert_eq!(
            status(&app, Method::POST, "/api/spaces", &ME).await,
            StatusCode::CREATED
        );
        assert_eq!(
            status(&app, Method::GET, "/healthz", &[]).await,
            StatusCode::OK
        );
    }

    #[tokio::test]
    async fn read_tokens_cannot_write() {
        let app = TestApp::with_tessera().await;
        let read = [
            ("x-tessera-user", "Nikhil"),
            ("x-tessera-via", "token"),
            ("x-tessera-token", "n8n"),
            ("x-tessera-scope", "read"),
        ];
        assert_eq!(
            status(&app, Method::GET, "/api/spaces", &read).await,
            StatusCode::OK
        );
        assert_eq!(
            status(&app, Method::POST, "/api/spaces", &read).await,
            StatusCode::FORBIDDEN
        );
    }

    #[tokio::test]
    async fn me_says_who_is_calling() {
        let app = TestApp::with_tessera().await;
        let token = [
            ("x-tessera-user", "Nikhil"),
            ("x-tessera-via", "token"),
            ("x-tessera-token", "mac-cli"),
            ("x-tessera-scope", "read-write"),
        ];
        let (status, body) = app.request_with(Method::GET, "/api/me", None, &token).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            serde_json::json!({"user": "Nikhil", "via": "token", "token": "mac-cli", "scope": "read-write"})
        );
        let (status, _) = app.request_with(Method::GET, "/api/me", None, &[]).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn dev_mode_needs_no_headers() {
        let app = TestApp::new().await;
        assert_eq!(
            status(&app, Method::GET, "/api/spaces", &[]).await,
            StatusCode::OK
        );
    }
}
