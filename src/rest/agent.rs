//! `/api/context` and `/api/batch`: the agent tools `get_context` and
//! `batch`, for the CLI and scripts. They answer just as the MCP tools do, and
//! a CLI from before areas and topics had those names keeps working with them.
//! Agents limited to some spaces never get here (see [`crate::auth`]).

use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::Value;

use crate::auth::Caller;
use crate::engine::Engine;
use crate::error::{ApiError, ApiResult};
use crate::mcp::tools::{Ctx, ToolResult};
use crate::mcp::{batch, context, renamed};

pub fn routes() -> Router<Engine> {
    Router::new()
        .route("/api/context", get(get_context))
        .route("/api/batch", post(run_batch))
}

fn answer(r: ToolResult) -> ApiResult<Json<Value>> {
    r.map(Json).map_err(|e| ApiError::BadRequest(e.0))
}

/// `GET /api/context`.
async fn get_context(State(engine): State<Engine>, caller: Caller) -> ApiResult<Json<Value>> {
    let ctx = Ctx {
        engine: &engine,
        caller: &caller,
        spaces: None,
        mcp: false,
        files: None,
    };
    answer(
        context::get_context(&ctx)
            .await
            .map(renamed::context_with_old),
    )
}

/// `POST /api/batch`: the body is batch's arguments.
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
    renamed::args("batch", &mut body);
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
        let (status, ctx) = app.get("/api/context").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(ctx["spaces"][1]["key"], "PER");

        let (status, out) = app
            .post(
                "/api/batch",
                json!({"steps": [{"tool": "create_task", "args": {"space": "PER", "title": "Renew passport"}}]}),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{out}");
        assert_eq!(out["steps"][0]["item"]["id"], "00000004");

        let (status, out) = app
            .post(
                "/api/batch",
                json!({"steps": [{"tool": "update_task", "args": {"id": "PER-9", "title": "x"}}]}),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(
            out.to_string().contains("step 1 (update_task): no task"),
            "{out}"
        );
    }

    #[tokio::test]
    async fn an_older_cli_still_works() {
        let app = TestApp::new().await;
        seed(&app).await;
        let (status, out) = app
            .post(
                "/api/batch",
                json!({"steps": [
                    {"tool": "create_interest", "args": {"name": "Rust", "state": "active"}},
                    {"tool": "create_project", "args": {"space": "PER", "name": "Press", "interest": "Rust"}, "as": "p"},
                    {"tool": "create_task", "args": {"space": "PER", "title": "Print", "project": "@p"}},
                    {"tool": "update_task", "args": {"id": "00000004", "project": null, "interest": "Rust"}},
                ]}),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{out}");
        let (_, ctx) = app.get("/api/context").await;
        let personal = &ctx["spaces"][1];
        assert_eq!(personal["projects"], personal["topics"]);
        assert_eq!(personal["projects"][0]["name"], "Press");
        assert_eq!(personal["interests"][0]["name"], "Rust");
        assert_eq!(personal["inbox"], personal["no_area"]);
        assert!(ctx["shared"]["interests"].is_array(), "{ctx}");
    }
}
