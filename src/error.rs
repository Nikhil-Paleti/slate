//! JSON errors for the HTTP API: `{"error": {"code": ..., "message": ...}}`.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::json;

use crate::model::Reject;

#[derive(Debug)]
pub enum ApiError {
    BadRequest(String),
    Unauthorized,
    Forbidden(String),
    NotFound(String),
    Conflict(String),
    /// A sync cursor this copy of the log never gave out, as after a
    /// restore from a backup: the device should start over from 0.
    CursorUnknown,
    /// Turned away with a status of its own, like 413.
    Refused(StatusCode, Reject),
    /// A path from before `/api/v2`, and what its caller should do.
    OldClient(&'static str),
    /// A write the engine turned away.
    Rejected(Reject),
    Internal(anyhow::Error),
}

impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        let e = match e.downcast::<ApiError>() {
            Ok(a) => return a,
            Err(e) => e,
        };
        match e.downcast::<Reject>() {
            Ok(r) => ApiError::Rejected(r),
            Err(e) => ApiError::Internal(e),
        }
    }
}

/// So an `ApiError` can leave a write closure as an `anyhow` error (which
/// rolls the write back) and come out the other side unchanged.
impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::BadRequest(m)
            | ApiError::Forbidden(m)
            | ApiError::NotFound(m)
            | ApiError::Conflict(m) => f.write_str(m),
            ApiError::Unauthorized => f.write_str("not signed in"),
            ApiError::CursorUnknown => f.write_str("cursor unknown"),
            ApiError::OldClient(m) => f.write_str(m),
            ApiError::Rejected(r) | ApiError::Refused(_, r) => f.write_str(&r.message),
            ApiError::Internal(e) => write!(f, "{e:#}"),
        }
    }
}

impl std::error::Error for ApiError {}

impl From<Reject> for ApiError {
    fn from(r: Reject) -> Self {
        ApiError::Rejected(r)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            ApiError::BadRequest(m) => (StatusCode::BAD_REQUEST, "bad_request", m),
            ApiError::Unauthorized => (
                StatusCode::UNAUTHORIZED,
                "unauthorized",
                "sign in, or send a token, through the login proxy in front of slate".into(),
            ),
            ApiError::Forbidden(m) => (StatusCode::FORBIDDEN, "forbidden", m),
            ApiError::NotFound(m) => (StatusCode::NOT_FOUND, "not_found", m),
            ApiError::Conflict(m) => (StatusCode::CONFLICT, "conflict", m),
            ApiError::CursorUnknown => (
                StatusCode::CONFLICT,
                "cursor_unknown",
                "the server's data was restored or replaced; pull again from 0".into(),
            ),
            ApiError::Refused(status, r) => (status, r.code, r.message),
            ApiError::OldClient(m) => (StatusCode::UPGRADE_REQUIRED, "old_client", m.into()),
            ApiError::Rejected(r) => (StatusCode::UNPROCESSABLE_ENTITY, r.code, r.message),
            ApiError::Internal(e) => {
                tracing::error!(error = format!("{e:#}"), "request failed");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal",
                    "internal error".into(),
                )
            }
        };
        (
            status,
            Json(json!({ "error": { "code": code, "message": message } })),
        )
            .into_response()
    }
}

pub type ApiResult<T> = Result<T, ApiError>;
