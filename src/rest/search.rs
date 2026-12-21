//! `/api/search`: full-text search over tasks, notes and projects,
//! archived work included unless asked otherwise.

use axum::extract::{Query, State};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::archive::Show;
use crate::engine::Engine;
use crate::error::{ApiError, ApiResult};
use crate::habits::parse_date;

pub fn routes() -> Router<Engine> {
    Router::new().route("/api/search", get(search))
}

#[derive(Debug, Default, Deserialize)]
pub struct SearchQuery {
    pub q: Option<String>,
    pub space: Option<String>,
    pub project: Option<String>,
    pub interest: Option<String>,
    /// `task`, `note` or `project`; all three when left out.
    pub kind: Option<String>,
    /// One status or several, comma separated.
    pub status: Option<String>,
    /// YYYY-MM-DD bounds, both included, on when work closed, or was made
    /// if it's open. Days run 4 AM to 4 AM like the rest of slate.
    pub from: Option<String>,
    pub to: Option<String>,
    /// `include` (the default), `only` or `exclude`.
    pub archived: Option<String>,
    pub limit: Option<i64>,
}

/// Turns query parameters into a [`crate::search::Query`].
pub fn query(p: SearchQuery) -> Result<crate::search::Query, ApiError> {
    let bad = ApiError::BadRequest;
    let day = |name: &str, s: &Option<String>| -> Result<Option<jiff::civil::Date>, ApiError> {
        s.as_deref()
            .map(|s| parse_date(s).ok_or_else(|| bad(format!("{name} must be YYYY-MM-DD"))))
            .transpose()
    };
    let (from, to) = (day("from", &p.from)?, day("to", &p.to)?);
    let between = match (from, to) {
        (None, None) => None,
        (from, to) => {
            let from = from.unwrap_or(jiff::civil::date(1970, 1, 2));
            let to = to.unwrap_or(jiff::civil::date(9998, 12, 30));
            if to < from {
                return Err(bad("to comes before from".into()));
            }
            Some(crate::timer::days_ms(from, to).map_err(|e| bad(e.to_string()))?)
        }
    };
    Ok(crate::search::Query {
        q: p.q.unwrap_or_default(),
        space: p.space,
        spaces: None,
        project: p.project,
        interest: p.interest,
        kind: p.kind,
        status: p
            .status
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect(),
        between,
        archived: Some(Show::parse(Some(p.archived.as_deref().unwrap_or("include"))).map_err(bad)?),
        limit: p.limit,
    })
}

/// `GET /api/search?q=words[&space=][&project=][&interest=][&kind=][&status=]
/// [&from=][&to=][&archived=][&limit=]`: live work first, then archived,
/// best match first, each with the fields that matched and a snippet.
async fn search(
    State(engine): State<Engine>,
    Query(p): Query<SearchQuery>,
) -> ApiResult<Json<Value>> {
    let q = query(p)?;
    let results = engine
        .db
        .call(move |c| Ok(crate::search::run(c, &q)))
        .await?
        .map_err(ApiError::BadRequest)?;
    Ok(Json(json!({ "results": results })))
}

#[cfg(test)]
mod tests {
    use crate::testutil::TestApp;
    use axum::http::StatusCode;
    use serde_json::{Value, json};

    async fn seed(app: &TestApp) {
        let changes: Vec<Value> = [
            ("space", "p", json!({"name": "Personal", "key": "PER"})),
            ("interest", "k", json!({"name": "Kernels"})),
            ("project", "mm", json!({"space_id": "p", "name": "Matmul study", "interest_id": "k", "description": "tiling"})),
            ("task", "a", json!({"space_id": "p", "project_id": "mm", "title": "Write a tiled matmul", "status": "done"})),
            ("task", "b", json!({"space_id": "p", "title": "Read about kernels", "description": "warp shuffles"})),
            ("task", "n", json!({"space_id": "p", "project_id": "mm", "title": "CUTLASS docs", "kind": "note", "description": "tiled layouts"})),
            ("task", "old", json!({"space_id": "p", "title": "Old tiled sketch", "archived_at": 1_800_000_000_000_i64})),
            ("checkitem", "c", json!({"task_id": "b", "text": "Shared memory tiling"})),
        ]
        .iter()
        .enumerate()
        .flat_map(|(n, (e, id, f))| {
            f.as_object().unwrap().iter().enumerate().map(move |(m, (k, v))| {
                let hlc = crate::hlc::Hlc { ms: crate::hlc::wall_ms(), counter: (n * 20 + m) as u32, node: "mac".into() };
                json!({"entity": e, "id": id, "field": k, "value": v, "hlc": hlc.to_string()})
            })
        })
        .collect();
        let (_, res) = app
            .post(
                "/api/sync/push",
                json!({"client_id": "mac", "changes": changes}),
            )
            .await;
        for r in res["results"].as_array().unwrap() {
            assert_eq!(r["result"], "accepted", "{r}");
        }
    }

    async fn ids(app: &TestApp, query: &str) -> Vec<String> {
        let (status, body) = app.get(&format!("/api/search?{query}")).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| {
                let item = if r["kind"] == "project" {
                    &r["project"]
                } else {
                    &r["task"]
                };
                item["id"].as_str().unwrap().to_owned()
            })
            .collect()
    }

    fn sorted(mut v: Vec<String>) -> Vec<String> {
        v.sort();
        v
    }

    #[tokio::test]
    async fn finds_words_anywhere_archived_last() {
        let app = TestApp::new().await;
        seed(&app).await;
        let all = ids(&app, "q=til").await;
        assert_eq!(
            all.last().map(String::as_str),
            Some("old"),
            "archived last: {all:?}"
        );
        assert_eq!(sorted(all), ["a", "b", "mm", "n", "old"]);
        assert_eq!(ids(&app, "q=til&archived=exclude").await.len(), 4);
        assert_eq!(ids(&app, "q=til&archived=only").await, ["old"]);
        assert_eq!(
            sorted(ids(&app, "q=til&kind=task").await),
            ["a", "b", "old"]
        );
        assert_eq!(ids(&app, "q=til&kind=note").await, ["n"]);
        assert_eq!(ids(&app, "q=til&kind=project").await, ["mm"]);
        assert_eq!(
            sorted(ids(&app, "q=til&interest=k").await),
            ["a", "mm", "n"]
        );
        assert_eq!(
            sorted(ids(&app, "q=til&project=mm").await),
            ["a", "mm", "n"]
        );
        assert_eq!(ids(&app, "q=til&status=done&kind=task").await, ["a"]);
        assert_eq!(
            ids(&app, "q=%22shared%20memory%22").await,
            ["b"],
            "a phrase"
        );
        assert_eq!(
            ids(&app, "q=memory%20shared").await,
            ["b"],
            "every word, any order"
        );
        assert_eq!(ids(&app, "q=shared%20cutlass").await, Vec::<String>::new());

        let (_, body) = app.get("/api/search?q=shuffles").await;
        assert_eq!(body["results"][0]["matched"], json!(["description"]));
        assert_eq!(body["results"][0]["snippet"], "warp **shuffles**");
        let (_, body) = app.get("/api/search?q=memory").await;
        assert_eq!(body["results"][0]["matched"], json!(["checklist"]));
    }

    #[tokio::test]
    async fn filters_by_when_work_closed() {
        let app = TestApp::new().await;
        seed(&app).await;
        let today = crate::habits::server_today().to_string();
        assert!(
            ids(&app, &format!("q=matmul&from={today}&to={today}"))
                .await
                .contains(&"a".to_owned())
        );
        assert_eq!(
            ids(&app, "q=matmul&to=2000-01-01").await,
            Vec::<String>::new()
        );
    }

    #[tokio::test]
    async fn bad_searches() {
        let app = TestApp::new().await;
        for q in [
            "",
            "q=",
            "q=%22%22",
            "q=x&kind=habit",
            "q=x&status=soon",
            "q=x&from=May",
            "q=x&archived=maybe",
            "q=x&from=2026-02-01&to=2026-01-01",
        ] {
            let (status, _) = app.get(&format!("/api/search?{q}")).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{q}");
        }
    }
}
