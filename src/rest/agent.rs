//! `/api/v2/context` and `/api/v2/batch`: the agent tools `get_context` and
//! `batch`, for the CLI and scripts. They answer just as the MCP tools do, and
//! a CLI from before spaces and topics had those names keeps working with them.
//! Agents limited to some spaces never get here (see [`crate::auth`]).

use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::Value;

use crate::auth::Caller;
use crate::engine::Engine;
use crate::error::{ApiError, ApiResult};
use crate::mcp::tools::{Ctx, ToolResult, old_names};
use crate::mcp::{batch, context};

pub fn routes() -> Router<Engine> {
    Router::new()
        .route("/api/v2/context", get(get_context))
        .route("/api/v2/batch", post(run_batch))
}

fn answer(r: ToolResult) -> ApiResult<Json<Value>> {
    r.map(Json).map_err(|e| ApiError::BadRequest(e.0))
}

/// `GET /api/v2/context`.
async fn get_context(State(engine): State<Engine>, caller: Caller) -> ApiResult<Json<Value>> {
    let ctx = Ctx {
        engine: &engine,
        caller: &caller,
        spaces: None,
        mcp: false,
        files: None,
    };
    answer(context::get_context(&ctx).await)
}

/// `POST /api/v2/batch`: the body is batch's arguments.
async fn run_batch(
    State(engine): State<Engine>,
    caller: Caller,
    Json(mut body): Json<Value>,
) -> ApiResult<Json<Value>> {
    let ctx = Ctx {
        engine: &engine,
        caller: &caller,
        spaces: None,
        mcp: false,
        files: None,
    };
    if let Err(e) = old_names(&engine, "batch", &mut body).await {
        return answer(Err(e));
    }
    answer(batch::batch(&ctx, body).await)
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::seed;
    use crate::testutil::TestApp;
    use axum::http::StatusCode;
    use serde_json::json;

    #[tokio::test]
    async fn context_and_batch_over_rest() {
        let app = TestApp::new().await;
        seed(&app).await;
        let (status, ctx) = app.get("/api/v2/context").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(ctx["spaces"][1]["name"], "Personal");

        let (status, out) = app
            .post(
                "/api/v2/batch",
                json!({"steps": [{"tool": "create_task", "args": {"title": "Renew passport", "estimate": 30, "do_on": "2026-12-21"}}]}),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{out}");
        assert_eq!(out["steps"][0]["item"]["id"], "00000004");

        let (status, out) = app
            .post(
                "/api/v2/batch",
                json!({"steps": [{"tool": "update_task", "args": {"id": "PER-9", "title": "x"}}]}),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(
            out.to_string().contains("step 1 (update_task): no task"),
            "{out}"
        );
    }
}
