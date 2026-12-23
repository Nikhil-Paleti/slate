//! `/api/v2/files`: pictures for descriptions.
//!
//! `POST` takes one as the body, as it is. `GET /{id}` says what it is, and
//! `GET /{id}/content` gives it back. Show one in any text with the
//! `markdown` the answer holds.

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::Value;

use super::not_found;
use crate::auth::Caller;
use crate::engine::Engine;
use crate::error::{ApiError, ApiResult};
use crate::files::{Files, Refused, picture, record};
use crate::model::{Entity, Reject, valid_id};

pub fn routes() -> Router<Engine> {
    Router::new()
        .route("/api/v2/files", post(add))
        .route("/api/v2/files/{id}", get(one))
        .route("/api/v2/files/{id}/content", get(content))
}

#[derive(Deserialize)]
struct New {
    #[serde(default)]
    name: String,
    /// The id a device gave it before sending, so sending it twice is safe.
    id: Option<String>,
}

/// `POST /api/v2/files?name=garden.png&id=...`: 201 with the new file, or
/// 200 with the first when the id is in use.
async fn add(
    State(engine): State<Engine>,
    Extension(files): Extension<Files>,
    caller: Caller,
    Query(new): Query<New>,
    body: Body,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let mut body = body.into_data_stream();
    let added = async {
        let id = new.id.unwrap_or_else(|| uuid::Uuid::now_v7().to_string());
        if !valid_id(&id) {
            let rule = "id is 1-64 letters, digits, _ or -";
            return Err(ApiError::BadRequest(rule.into()));
        }
        if let Some(file) = find(&engine, &id).await? {
            return Ok((StatusCode::OK, file));
        }
        let max = engine.db.call(|c| Ok(record::limit(c)?)).await?;
        let file = files.receive(&mut body, max).await?;
        let new = files
            .keep(&engine, caller.author(), &id, &new.name, file)
            .await?;
        let status = if new {
            StatusCode::CREATED
        } else {
            StatusCode::OK
        };
        let file = find(&engine, &id).await?.ok_or_else(missing)?;
        Ok((status, file))
    }
    .await;
    // A browser that's still sending when the answer comes shows a broken
    // connection, not the answer. So the rest is read, and thrown away.
    while let Some(Ok(_)) = body.next().await {}
    added.map(|(status, file)| (status, Json(file)))
}

impl From<Refused> for ApiError {
    fn from(why: Refused) -> Self {
        let refused =
            |status, code, message: &str| ApiError::Refused(status, Reject::new(code, message));
        match why {
            Refused::TooLarge => refused(
                StatusCode::PAYLOAD_TOO_LARGE,
                "too_large",
                "the picture is over the limit in Settings",
            ),
            Refused::NotAPicture => refused(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "not_a_picture",
                picture::NOT_A_PICTURE,
            ),
            Refused::CutShort => ApiError::BadRequest("the picture didn't arrive whole".into()),
            Refused::Io(e) if e.kind() == std::io::ErrorKind::StorageFull => refused(
                StatusCode::INSUFFICIENT_STORAGE,
                "no_room",
                "the server has no room left for it",
            ),
            Refused::Io(e) => ApiError::Internal(e.into()),
        }
    }
}

async fn find(engine: &Engine, id: &str) -> ApiResult<Option<Value>> {
    let id = id.to_owned();
    Ok(engine.db.call(move |c| Ok(record::read(c, &id)?)).await?)
}

fn missing() -> ApiError {
    not_found(Entity::File)
}

async fn one(State(engine): State<Engine>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let file = find(&engine, &id).await?.ok_or_else(missing)?;
    Ok(Json(file))
}

/// The picture itself, under rules that let nothing in it run, wherever
/// it's opened.
async fn content(
    State(engine): State<Engine>,
    Extension(files): Extension<Files>,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    let file = find(&engine, &id).await?.ok_or_else(missing)?;
    let bytes = files
        .store
        .open(&id)
        .await
        .map_err(anyhow::Error::from)?
        .ok_or_else(missing)?;
    let mime = file["mime"].as_str().unwrap_or_default();
    let headers = [
        (
            header::CONTENT_TYPE,
            HeaderValue::from_str(mime).map_err(anyhow::Error::from)?,
        ),
        (
            header::CONTENT_LENGTH,
            file["size"].as_i64().unwrap_or_default().into(),
        ),
        (
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("default-src 'none'; sandbox"),
        ),
        (
            header::HeaderName::from_static("cross-origin-resource-policy"),
            HeaderValue::from_static("same-origin"),
        ),
    ];
    Ok((headers, Body::from_stream(bytes)).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{PNG, TestApp};
    use axum::http::{Method, Request};
    use futures_util::stream;
    use http_body_util::BodyExt;
    use serde_json::json;
    use tower::ServiceExt;

    async fn app(dir: &std::path::Path) -> TestApp {
        let mut app = TestApp::new().await;
        app.router = app.router.layer(Extension(Files::in_folder(dir).unwrap()));
        app
    }

    async fn call(app: &TestApp, method: Method, uri: &str, body: Body) -> Response {
        let req = Request::builder().method(method).uri(uri).body(body);
        app.router.clone().oneshot(req.unwrap()).await.unwrap()
    }

    async fn send(app: &TestApp, uri: &str, body: impl Into<Body>) -> (StatusCode, Value) {
        let res = call(app, Method::POST, uri, body.into()).await;
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    #[tokio::test]
    async fn a_picture_comes_back_as_it_was_sent() {
        let tmp = tempfile::tempdir().unwrap();
        let app = app(tmp.path()).await;
        let (status, file) = send(&app, "/api/v2/files?name=Garden%20gate.png", PNG).await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(
            (&file["name"], &file["width"]),
            (&json!("Garden gate.png"), &json!(3))
        );
        let uri = format!("/api/v2/files/{}", file["id"].as_str().unwrap());
        assert_eq!(app.get(&uri).await, (StatusCode::OK, file));

        let res = call(&app, Method::GET, &format!("{uri}/content"), Body::empty()).await;
        let h = |name: &str| res.headers()[name].to_str().unwrap().to_owned();
        assert_eq!(
            (h("content-type"), h("content-length")),
            ("image/png".into(), "29".into())
        );
        assert_eq!(h("content-security-policy"), "default-src 'none'; sandbox");
        assert_eq!(h("x-content-type-options"), "nosniff");
        assert_eq!(h("cache-control"), "no-store");
        assert_eq!(res.into_body().collect().await.unwrap().to_bytes(), PNG);
    }

    #[tokio::test]
    async fn sending_it_twice_keeps_the_first() {
        let tmp = tempfile::tempdir().unwrap();
        let app = app(tmp.path()).await;
        let (_, first) = send(&app, "/api/v2/files?id=a1&name=one.png", PNG).await;
        let (status, second) = send(&app, "/api/v2/files?id=a1&name=two.png", "junk").await;
        assert_eq!((status, second), (StatusCode::OK, first));
        let (status, _) = send(&app, "/api/v2/files?id=../a", PNG).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn says_why_it_refuses_after_reading_all_of_it() {
        let tmp = tempfile::tempdir().unwrap();
        let app = app(tmp.path()).await;
        let (status, e) = send(&app, "/api/v2/files", "<svg onload=x>").await;
        assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
        assert_eq!(e["error"]["code"], "not_a_picture");

        let limit = Some(json!({"file_max_mb": 1}));
        app.request(Method::PATCH, "/api/v2/settings", limit).await;
        let read = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = read.clone();
        let parts = stream::iter((0..5).map(move |_| {
            count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Ok::<_, std::io::Error>(vec![0u8; 600 * 1024])
        }));
        let (status, e) = send(&app, "/api/v2/files", Body::from_stream(parts)).await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(e["error"]["code"], "too_large");
        assert_eq!(read.load(std::sync::atomic::Ordering::Relaxed), 5);

        for uri in ["/api/v2/files/nope", "/api/v2/files/nope/content"] {
            assert_eq!(app.get(uri).await.0, StatusCode::NOT_FOUND);
        }
    }
}
