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
    /// A write the engine turned away.
    Rejected(Reject),
    Internal(anyhow::Error),
}

impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        match e.downcast::<Reject>() {
            Ok(r) => ApiError::Rejected(r),
            Err(e) => ApiError::Internal(e),
        }
    }
}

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
                "sign in through tessera, or send a tessera token".into(),
            ),
            ApiError::Forbidden(m) => (StatusCode::FORBIDDEN, "forbidden", m),
            ApiError::NotFound(m) => (StatusCode::NOT_FOUND, "not_found", m),
            ApiError::Conflict(m) => (StatusCode::CONFLICT, "conflict", m),
            ApiError::CursorUnknown => (
                StatusCode::CONFLICT,
                "cursor_unknown",
                "the server's data was restored or replaced; pull again from 0".into(),
            ),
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
