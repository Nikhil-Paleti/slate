//! Writes only from slate's own pages or from programs that aren't browsers.
//!
//! The login proxy signs a browser in with a cookie, and a browser sends
//! that cookie with a form or `fetch` from any other site. So every request
//! that can change something (anything but GET, HEAD and OPTIONS, and every
//! call to `/mcp`) must show it came from slate's own origin, when the
//! browser says where it came from:
//!
//! - `Sec-Fetch-Site`, if sent, must be `same-origin` or `none`.
//! - `Origin`, if sent, must be the host the request was sent to (`Host`).
//!   `X-Forwarded-Host` is never trusted for this.
//!
//! The CLI and agents send neither header and get through; they prove who
//! they are with a token, not a cookie. The proxy must pass `Host` on as
//! the browser sent it (Caddy does; nginx needs `proxy_set_header Host
//! $host`).

use axum::extract::Request;
use axum::http::{HeaderMap, Method, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::error::ApiError;

/// Refuses a write that a browser says came from another site.
pub async fn guard(req: Request, next: Next) -> Response {
    let reads = matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS)
        && req.uri().path() != "/mcp";
    if reads || allowed(req.headers()) {
        next.run(req).await
    } else {
        ApiError::Forbidden("this request came from another site".into()).into_response()
    }
}

fn allowed(h: &HeaderMap) -> bool {
    let one = |name: header::HeaderName| {
        let mut all = h.get_all(name).iter();
        match (all.next(), all.next()) {
            (None, _) => Ok(None),
            (Some(v), None) => v.to_str().map(Some).map_err(|_| ()),
            _ => Err(()),
        }
    };
    let Ok(fetch_site) = one(header::HeaderName::from_static("sec-fetch-site")) else {
        return false;
    };
    if let Some(site) = fetch_site
        && !matches!(site.trim(), "same-origin" | "none")
    {
        return false;
    }
    let Ok(origin) = one(header::ORIGIN) else {
        return false;
    };
    let Some(origin) = origin else {
        return true;
    };
    let Ok(Some(host)) = one(header::HOST) else {
        return false;
    };
    // `scheme://host[:port]`, nothing after; `null` and anything odd fail.
    let origin_host = origin
        .trim()
        .split_once("://")
        .map(|(_, rest)| rest)
        .filter(|rest| !rest.is_empty() && !rest.contains('/'));
    origin_host.is_some_and(|o| o.eq_ignore_ascii_case(host.trim()))
}

#[cfg(test)]
mod tests {
    use super::allowed;
    use axum::http::{HeaderMap, HeaderName, HeaderValue};

    fn h(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut m = HeaderMap::new();
        for (k, v) in pairs {
            m.append(
                HeaderName::from_bytes(k.as_bytes()).unwrap(),
                HeaderValue::from_str(v).unwrap(),
            );
        }
        m
    }

    #[test]
    fn own_pages_and_non_browsers_may_write() {
        assert!(allowed(&h(&[])), "CLI and agents send neither");
        assert!(allowed(&h(&[("host", "slate.example")])));
        assert!(allowed(&h(&[
            ("sec-fetch-site", "same-origin"),
            ("origin", "https://slate.example"),
            ("host", "slate.example"),
        ])));
        assert!(allowed(&h(&[
            ("origin", "http://localhost:5173"),
            ("host", "localhost:5173"),
        ])));
        assert!(
            allowed(&h(&[("sec-fetch-site", "none")])),
            "typed in the bar"
        );
    }

    #[test]
    fn other_sites_may_not() {
        for bad in [
            vec![("sec-fetch-site", "cross-site")],
            vec![("sec-fetch-site", "same-site")],
            vec![
                ("origin", "https://evil.example"),
                ("host", "slate.example"),
            ],
            vec![("origin", "null"), ("host", "slate.example")],
            vec![
                ("origin", "https://slate.example.evil.example"),
                ("host", "slate.example"),
            ],
            vec![
                ("origin", "https://slate.example/x"),
                ("host", "slate.example"),
            ],
            vec![("origin", "https://slate.example")],
            vec![
                ("origin", "https://evil.example"),
                ("host", "slate.example"),
                ("x-forwarded-host", "evil.example"),
            ],
            vec![
                ("origin", "https://slate.example"),
                ("origin", "https://evil.example"),
                ("host", "slate.example"),
            ],
            vec![
                ("sec-fetch-site", "same-origin"),
                ("sec-fetch-site", "cross-site"),
            ],
        ] {
            assert!(!allowed(&h(&bad)), "{bad:?}");
        }
    }

    #[tokio::test]
    async fn the_api_turns_away_other_sites_writes() {
        use crate::testutil::TestApp;
        use axum::http::{Method, StatusCode};
        let app = TestApp::new().await;
        let evil = [
            ("origin", "https://evil.example"),
            ("host", "slate.example"),
        ];
        let space = serde_json::json!({"name": "Home", "key": "HOM"});
        let (code, _) = app
            .request_with(Method::POST, "/api/spaces", Some(space.clone()), &evil)
            .await;
        assert_eq!(code, StatusCode::FORBIDDEN);
        let (code, _) = app
            .request_with(Method::GET, "/api/spaces", None, &evil)
            .await;
        assert_eq!(code, StatusCode::OK, "reads are left to CORS");
        let own = [
            ("origin", "https://slate.example"),
            ("host", "slate.example"),
        ];
        let (code, _) = app
            .request_with(Method::POST, "/api/spaces", Some(space), &own)
            .await;
        assert_eq!(code, StatusCode::CREATED);
    }
}
