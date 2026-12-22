//! `/api/review`: what was finished in a period, by interest and project,
//! with the time tracked in it.

use axum::extract::{Query, State};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::Value;

use crate::engine::Engine;
use crate::error::{ApiError, ApiResult};
use crate::habits::{parse_date, server_today};

pub fn routes() -> Router<Engine> {
    Router::new().route("/api/review", get(review))
}

#[derive(Debug, Default, Deserialize)]
pub struct ReviewQuery {
    /// First day, YYYY-MM-DD.
    pub from: Option<String>,
    /// Last day, YYYY-MM-DD, included; today when left out.
    pub to: Option<String>,
    pub space: Option<String>,
}

/// The period as `[from, to)` Unix ms, and its days, from the query.
pub fn period(
    from: Option<&str>,
    to: Option<&str>,
) -> Result<(i64, i64, String, String), ApiError> {
    let bad = |m: &str| ApiError::BadRequest(m.into());
    let from = parse_date(from.ok_or_else(|| bad("from is needed, as YYYY-MM-DD"))?)
        .ok_or_else(|| bad("from must be YYYY-MM-DD"))?;
    let to = match to {
        Some(s) => parse_date(s).ok_or_else(|| bad("to must be YYYY-MM-DD"))?,
        None => server_today(),
    };
    if to < from {
        return Err(bad("to comes before from"));
    }
    let (start, end) =
        crate::timer::days_ms(from, to).map_err(|e| ApiError::BadRequest(e.to_string()))?;
    Ok((start, end, from.to_string(), to.to_string()))
}

/// `GET /api/review?from=2026-01-01[&to=2026-12-31][&space=]`: tasks done
/// and projects finished in those days, by interest and then project, with
/// the time tracked in them and how many tasks were canceled. Days run
/// 4 AM to 4 AM like time reports. Archived work counts.
async fn review(
    State(engine): State<Engine>,
    Query(q): Query<ReviewQuery>,
) -> ApiResult<Json<Value>> {
    let (start, end, from, to) = period(q.from.as_deref(), q.to.as_deref())?;
    let mut out = engine
        .db
        .call(move |c| {
            Ok(crate::review::review(
                c,
                start,
                end,
                crate::timer::now_ms(),
                q.space.as_deref(),
                None,
            )?)
        })
        .await?;
    out["from"] = from.into();
    out["to"] = to.into();
    Ok(Json(out))
}

#[cfg(test)]
mod tests {
    use crate::testutil::TestApp;
    use axum::http::StatusCode;
    use serde_json::{Value, json};

    #[tokio::test]
    async fn groups_finished_work_by_interest_and_project() {
        let app = TestApp::new().await;
        let now = crate::hlc::wall_ms() as i64;
        let rows = [
            ("space", "p", json!({"name": "Personal", "key": "PER"})),
            ("interest", "k", json!({"name": "Kernels"})),
            (
                "project",
                "mm",
                json!({"space_id": "p", "name": "Matmul", "interest_id": "k", "status": "done", "archived_at": now}),
            ),
            (
                "task",
                "a",
                json!({"space_id": "p", "project_id": "mm", "title": "Tile it", "status": "done"}),
            ),
            (
                "task",
                "b",
                json!({"space_id": "p", "project_id": "mm", "title": "Skip it", "status": "canceled"}),
            ),
            (
                "task",
                "c",
                json!({"space_id": "p", "title": "Groceries", "status": "done"}),
            ),
            ("task", "d", json!({"space_id": "p", "title": "Still open"})),
            (
                "task",
                "n",
                json!({"space_id": "p", "project_id": "mm", "title": "A note", "kind": "note", "status": "done"}),
            ),
            (
                "timeentry",
                "e",
                json!({"task_id": "d", "started_at": now - 3_600_000, "ended_at": now - 1_800_000}),
            ),
        ];
        let changes: Vec<Value> = rows
            .iter()
            .enumerate()
            .flat_map(|(n, (e, id, f))| {
                f.as_object().unwrap().iter().enumerate().map(move |(m, (k, v))| {
                    let hlc = crate::hlc::Hlc { ms: now as u64, counter: (n * 20 + m) as u32, node: "mac".into() };
                    json!({"entity": e, "id": id, "field": k, "value": v, "hlc": hlc.to_string()})
                })
            })
            .collect();
        app.post(
            "/api/sync/push",
            json!({"client_id": "mac", "changes": changes}),
        )
        .await;

        let today = crate::habits::server_today();
        let from = today.checked_sub(jiff::Span::new().days(1)).unwrap();
        let (status, r) = app.get(&format!("/api/review?from={from}")).await;
        assert_eq!(status, StatusCode::OK, "{r}");
        assert_eq!(r["to"], today.to_string());
        assert_eq!(
            (r["done"].clone(), r["canceled"].clone()),
            (json!(2), json!(1)),
            "notes don't count"
        );
        assert_eq!(r["projects_finished"], 1, "archived work counts");
        assert_eq!(r["time_ms"], 1_800_000);
        let kernels = &r["interests"][0];
        assert_eq!(kernels["interest"]["name"], "Kernels");
        assert_eq!(kernels["projects"][0]["project"]["name"], "Matmul");
        assert_eq!(kernels["projects"][0]["done"][0]["title"], "Tile it");
        assert_eq!(kernels["projects"][0]["canceled"], 1);
        assert!(kernels["projects"][0]["project"]["finished_at"].is_i64());
        let loose = &r["interests"][1];
        assert_eq!(loose["interest"], Value::Null);
        assert_eq!(loose["time_ms"], 1_800_000);
        assert_eq!(loose["projects"][0]["done"][0]["title"], "Groceries");

        let (_, empty) = app.get("/api/review?from=2001-01-01&to=2001-12-31").await;
        assert_eq!(empty["interests"], json!([]));
        for bad in ["", "?from=May", "?from=2026-02-01&to=2026-01-01"] {
            let (status, _) = app.get(&format!("/api/review{bad}")).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
        }
    }
}
