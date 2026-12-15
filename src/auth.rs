//! Who is calling. slate has no login of its own: Caddy asks tessera about
//! every request (`forward_auth`) and passes on who it is in `X-Tessera-*`
//! headers, after dropping any the client sent.
//!
//! Those headers only mean something if they came from the proxy, so the
//! proxy also sends a shared secret in `X-Slate-Proxy-Secret`. Every request
//! but `/healthz` needs it, the web app's files included; anything else that
//! can reach slate's port (another program on the machine, a web page using
//! DNS rebinding) is refused before slate looks at who it says it is.
//!
//! slate is for one person. `SLATE_OWNER` names them, as the proxy names
//! users; anyone else the proxy lets in is refused.

use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, ensure};
use axum::extract::{FromRequestParts, Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, Method};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::error::ApiError;

/// The header the proxy proves itself with.
pub const PROXY_SECRET_HEADER: &str = "x-slate-proxy-secret";

/// How the API learns who is calling.
#[derive(Clone, Debug)]
pub enum Auth {
    /// Trust tessera's headers, set by the proxy, on requests that carry the
    /// proxy's secret, and let in only the owner. Anything else is refused.
    Tessera { secrets: ProxySecrets, owner: Owner },
    /// Local development: every request is this user, no headers needed.
    Dev(String),
}

/// The one user slate serves, exactly as the proxy names them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Owner(Arc<str>);

impl Owner {
    pub fn new(name: &str) -> anyhow::Result<Self> {
        let name = name.trim();
        ensure!(!name.is_empty(), "SLATE_OWNER is empty");
        Ok(Owner(name.into()))
    }

    fn is(&self, user: &str) -> bool {
        *self.0 == *user
    }
}

/// The secrets the proxy may send: the current one and, while you rotate it,
/// the next. Never printed, logged or sent back.
#[derive(Clone)]
pub struct ProxySecrets(Arc<Vec<Vec<u8>>>);

impl std::fmt::Debug for ProxySecrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ProxySecrets({} hidden)", self.0.len())
    }
}

impl ProxySecrets {
    /// Shortest secret slate takes: 32 bytes, like `openssl rand -hex 32`
    /// (which gives 64 characters).
    pub const MIN_LEN: usize = 32;

    /// One or two secrets, each at least [`Self::MIN_LEN`] bytes of
    /// printable ASCII (they travel in a header).
    pub fn new(secrets: Vec<String>) -> anyhow::Result<Self> {
        ensure!(
            matches!(secrets.len(), 1 | 2),
            "give one proxy secret, or two while you rotate (got {})",
            secrets.len()
        );
        for s in &secrets {
            ensure!(
                s.len() >= Self::MIN_LEN,
                "a proxy secret must be at least {} bytes; make one with `openssl rand -hex 32`",
                Self::MIN_LEN
            );
            ensure!(
                s.bytes().all(|b| b.is_ascii_graphic()),
                "a proxy secret may only hold printable ASCII with no spaces"
            );
        }
        Ok(Self(Arc::new(
            secrets.into_iter().map(String::into_bytes).collect(),
        )))
    }

    /// Reads the secret file: one secret per line (two while you rotate),
    /// blank lines ignored. On Unix the file must not be readable by group
    /// or others.
    pub fn from_file(path: &Path) -> anyhow::Result<Self> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(path)
                .with_context(|| format!("reading {}", path.display()))?
                .permissions()
                .mode();
            if mode & 0o077 != 0 {
                anyhow::bail!(
                    "{} is readable by others (mode {:o}); run `chmod 600` on it",
                    path.display(),
                    mode & 0o777
                );
            }
        }
        let text =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let secrets = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect();
        Self::new(secrets).with_context(|| format!("in {}", path.display()))
    }

    /// Whether `given` is one of the secrets. Every secret is compared, in
    /// time that doesn't depend on where the bytes differ.
    fn matches(&self, given: &[u8]) -> bool {
        self.0
            .iter()
            .fold(false, |found, s| found | constant_time_eq(s, given))
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let diff = a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y));
    std::hint::black_box(diff) == 0
}

/// Refuses every request that didn't come through the proxy, before routing,
/// and drops the secret so nothing after this sees it. `/healthz` stays open
/// so a deploy can check slate is up; it says nothing about the data.
pub async fn proxy_gate(State(auth): State<Auth>, mut req: Request, next: Next) -> Response {
    let Auth::Tessera { secrets, .. } = &auth else {
        return next.run(req).await;
    };
    let mut sent = req.headers().get_all(PROXY_SECRET_HEADER).iter();
    let ok = match (sent.next(), sent.next()) {
        (Some(secret), None) => secrets.matches(secret.as_bytes()),
        _ => false,
    };
    req.headers_mut().remove(PROXY_SECRET_HEADER);
    if ok || req.uri().path() == "/healthz" {
        next.run(req).await
    } else {
        ApiError::Unauthorized.into_response()
    }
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
        Auth::Tessera { owner, .. } => match Caller::from_headers(req.headers()) {
            Some(c) if owner.is(&c.user) => c,
            Some(_) => {
                return ApiError::Forbidden("this slate belongs to someone else".into())
                    .into_response();
            }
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

    #[tokio::test]
    async fn every_request_but_healthz_needs_the_proxy_secret() {
        use crate::testutil::PROXY_SECRET;
        let app = TestApp::with_tessera_raw().await;
        let me = |secret: &'static str| {
            let mut h = ME.to_vec();
            h.push((super::PROXY_SECRET_HEADER, secret));
            h
        };
        // Right headers, no secret: as if another program reached the port.
        for path in ["/api/spaces", "/", "/index.html", "/manifest.webmanifest"] {
            assert_eq!(
                status(&app, Method::GET, path, &ME).await,
                StatusCode::UNAUTHORIZED,
                "{path} without the secret"
            );
        }
        assert_eq!(
            status(&app, Method::POST, "/mcp", &ME).await,
            StatusCode::UNAUTHORIZED
        );
        let wrong = "wrong-secret-0123456789abcdef0123456789abcdef";
        assert_eq!(
            status(&app, Method::GET, "/api/spaces", &me(wrong)).await,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            status(&app, Method::GET, "/api/spaces", &me(&PROXY_SECRET[1..])).await,
            StatusCode::UNAUTHORIZED,
            "a prefix of the secret"
        );
        let mut twice = me(PROXY_SECRET);
        twice.push((super::PROXY_SECRET_HEADER, wrong));
        assert_eq!(
            status(&app, Method::GET, "/api/spaces", &twice).await,
            StatusCode::UNAUTHORIZED,
            "the secret sent twice"
        );
        assert_eq!(
            status(&app, Method::GET, "/api/spaces", &me(PROXY_SECRET)).await,
            StatusCode::OK
        );
        assert_eq!(
            status(&app, Method::GET, "/healthz", &[]).await,
            StatusCode::OK
        );
    }

    #[tokio::test]
    async fn only_the_owner_gets_in() {
        let app = TestApp::with_tessera().await;
        for user in ["Someone", "nikhil", "Nikhil2"] {
            let h = [
                ("x-tessera-user", user),
                ("x-tessera-via", "session"),
                ("x-tessera-scope", "read-write"),
            ];
            for (method, uri) in [
                (Method::GET, "/api/spaces"),
                (Method::GET, "/api/me"),
                (Method::POST, "/api/spaces"),
                (Method::POST, "/mcp"),
            ] {
                assert_eq!(
                    status(&app, method.clone(), uri, &h).await,
                    StatusCode::FORBIDDEN,
                    "{user} {method} {uri}"
                );
            }
        }
        assert_eq!(
            status(&app, Method::GET, "/api/me", &ME).await,
            StatusCode::OK
        );
    }

    #[test]
    fn the_owner_must_be_named() {
        assert!(super::Owner::new("").is_err());
        assert!(super::Owner::new("  ").is_err());
        assert!(super::Owner::new(" Nikhil ").unwrap().is("Nikhil"));
    }

    #[tokio::test]
    async fn a_second_secret_works_while_rotating() {
        let old = "old-secret-0123456789abcdef0123456789abcdef";
        let new = "new-secret-0123456789abcdef0123456789abcdef";
        let secrets = super::ProxySecrets::new(vec![old.into(), new.into()]).unwrap();
        let app = TestApp::on(
            crate::db::Db::open_in_memory().unwrap(),
            super::Auth::Tessera {
                secrets,
                owner: super::Owner::new(crate::testutil::OWNER).unwrap(),
            },
        )
        .await;
        for secret in [old, new] {
            let mut h = ME.to_vec();
            h.push((super::PROXY_SECRET_HEADER, secret));
            assert_eq!(
                status(&app, Method::GET, "/api/spaces", &h).await,
                StatusCode::OK
            );
        }
    }

    #[test]
    fn weak_or_odd_secrets_are_refused() {
        use super::ProxySecrets;
        let good = "a".repeat(ProxySecrets::MIN_LEN);
        assert!(ProxySecrets::new(vec![good.clone()]).is_ok());
        assert!(ProxySecrets::new(vec![]).is_err(), "none");
        assert!(
            ProxySecrets::new(vec![good.clone(), good.clone(), good.clone()]).is_err(),
            "three"
        );
        assert!(
            ProxySecrets::new(vec!["a".repeat(ProxySecrets::MIN_LEN - 1)]).is_err(),
            "too short"
        );
        assert!(
            ProxySecrets::new(vec![format!("{good} x")]).is_err(),
            "a space"
        );
        let shown = format!("{:?}", ProxySecrets::new(vec![good.clone()]).unwrap());
        assert!(!shown.contains(&good), "Debug must not print the secret");
    }

    #[cfg(unix)]
    #[test]
    fn the_secret_file_must_be_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("secret");
        let secret = "s".repeat(64);
        std::fs::write(&path, format!("{secret}\n\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        let err = super::ProxySecrets::from_file(&path).unwrap_err();
        assert!(err.to_string().contains("chmod 600"), "{err:#}");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        let secrets = super::ProxySecrets::from_file(&path).unwrap();
        assert!(secrets.matches(secret.as_bytes()));
        assert!(!format!("{err:#}").contains(&secret));
    }
}
