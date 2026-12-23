//! `/api/projects`, with progress computed from their tasks.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use rusqlite::{Connection, OptionalExtension, Row};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Fields, create, not_found, remove, update};
use crate::auth::Caller;
use crate::engine::Engine;
use crate::error::{ApiError, ApiResult};
use crate::model::Entity;

pub fn routes() -> Router<Engine> {
    Router::new()
        .route("/api/projects", get(list).post(post))
        .route("/api/projects/{id}", get(one).patch(patch).delete(delete))
}

/// Progress counts every live task in the project, subtasks included.
/// Canceled tasks don't count toward the total. Time adds up every
/// entry on the project's tasks.
static SELECT: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    format!(
        "SELECT p.id, p.space_id, p.name, p.description, p.status, p.position,
                p.created_at, p.updated_at, p.interest_id, p.archived_at,
                p.closed_at, p.color, {archived} AS archived, {areas} AS areas,
                count(i.id) FILTER (WHERE i.status != 'canceled') AS total,
                count(i.id) FILTER (WHERE i.status = 'done') AS done,
                {} AS time_ms
         FROM projects p
         LEFT JOIN tasks i ON i.project_id = p.id AND i.deleted = 0 AND i.kind = 'task'
         WHERE p.deleted = 0",
        crate::timer::project_sql("p.id"),
        archived = crate::archive::project_sql("p"),
        areas = crate::areas::topic_all("p"),
    )
});

/// A row of [`SELECT`], read by column name.
fn to_json(r: &Row<'_>) -> rusqlite::Result<Value> {
    let total: i64 = r.get("total")?;
    let done: i64 = r.get("done")?;
    let status: String = r.get("status")?;
    let archived: bool = r.get("archived")?;
    Ok(json!({
        "id": r.get::<_, String>("id")?,
        "space_id": r.get::<_, Option<String>>(1)?,
        "name": r.get::<_, String>("name")?,
        "description": r.get::<_, String>("description")?,
        "color": r.get::<_, String>("color")?,
        "closed": archived || matches!(status.as_str(), "done" | "canceled"),
        "status": status,
        "position": r.get::<_, String>("position")?,
        "created_at": r.get::<_, i64>("created_at")?,
        "updated_at": r.get::<_, i64>("updated_at")?,
        "interest_id": r.get::<_, Option<String>>(8)?,
        "areas": super::json_text(r, "areas")?,
        "archived_at": r.get::<_, Option<i64>>(9)?,
        "closed_at": r.get::<_, Option<i64>>(10)?,
        "archived": archived,
        "progress": {
            "done": done,
            "total": total,
            "fraction": if total == 0 { 0.0 } else { done as f64 / total as f64 },
        },
        "time_ms": r.get::<_, i64>("time_ms")?,
    }))
}

/// One live project by id, without its notes.
pub fn read(c: &Connection, id: &str) -> rusqlite::Result<Option<Value>> {
    c.query_row(
        &format!("{} AND p.id = ?1 GROUP BY p.id", *SELECT),
        [id],
        to_json,
    )
    .optional()
}

async fn fetch(engine: &Engine, id: String) -> ApiResult<Json<Value>> {
    engine
        .db
        .call(move |c| Ok(read(c, &id)?))
        .await?
        .map(Json)
        .ok_or_else(|| not_found(Entity::Project))
}

#[derive(Debug, Deserialize)]
struct ListQuery {
    space: Option<String>,
    status: Option<String>,
    /// `exclude` (the default), `only` or `include`; a project is archived
    /// when it is or its interest is.
    archived: Option<String>,
}

/// `GET /api/projects[?space=ID][&status=active][&archived=only]`, in
/// position order.
async fn list(State(engine): State<Engine>, Query(q): Query<ListQuery>) -> ApiResult<Json<Value>> {
    let show = crate::archive::Show::parse(q.archived.as_deref()).map_err(ApiError::BadRequest)?;
    let projects = engine
        .db
        .call(move |c| {
            let mut stmt = c.prepare_cached(&format!(
                "{} AND (?1 IS NULL OR p.space_id = ?1) AND (?2 IS NULL OR p.status = ?2){}
                 GROUP BY p.id ORDER BY p.position, p.created_at",
                *SELECT,
                show.clause(&crate::archive::project_sql("p")),
            ))?;
            let rows = stmt
                .query_map([q.space, q.status], to_json)?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
        .await?;
    Ok(Json(json!({ "projects": projects })))
}

async fn one(State(engine): State<Engine>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    fetch(&engine, id).await
}

/// `POST /api/projects` with `space_id`, `name` and its area or areas.
async fn post(
    State(engine): State<Engine>,
    caller: Caller,
    Json(body): Json<Fields>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let defaults = [
        ("description", json!("")),
        ("color", json!("")),
        ("status", json!(crate::defaults::PROJECT_STATUS)),
        ("position", json!("")),
        ("deleted", json!(false)),
    ];
    let id = create(
        &engine,
        caller.author(),
        Entity::Project,
        body,
        &defaults,
        &["space_id", "name"],
    )
    .await?;
    Ok((StatusCode::CREATED, fetch(&engine, id).await?))
}

async fn patch(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
    Json(body): Json<Fields>,
) -> ApiResult<Json<Value>> {
    update(&engine, caller.author(), Entity::Project, id.clone(), body).await?;
    fetch(&engine, id).await
}

async fn delete(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    remove(&engine, caller.author(), Entity::Project, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use crate::hlc::{self, Hlc};
    use crate::testutil::TestApp;
    use axum::http::{Method, StatusCode};
    use serde_json::{Value, json};

    /// Tasks come through sync here; the tasks API lands in a later PR.
    async fn task(app: &TestApp, id: &str, status: &str) {
        let at = |n: u32| {
            Hlc {
                ms: hlc::wall_ms(),
                counter: n,
                node: "mac".into(),
            }
            .to_string()
        };
        let set = |field: &str, value: Value, n| json!({"entity": "task", "id": id, "field": field, "value": value, "hlc": at(n)});
        app.post(
            "/api/sync/push",
            json!({"client_id": "mac", "changes": [
                set("space_id", json!("w"), 0),
                set("project_id", json!("launch"), 1),
                set("status", json!(status), 2),
            ]}),
        )
        .await;
    }

    #[tokio::test]
    async fn progress_counts_done_over_live_tasks() {
        let app = TestApp::new().await;
        app.area("a").await;
        app.post(
            "/api/spaces",
            json!({"id": "w", "name": "Work", "key": "WRK"}),
        )
        .await;
        let (status, p) = app
            .post(
                "/api/projects",
                json!({"id": "launch", "space_id": "w", "name": "Launch", "status": "active", "areas": ["a"]}),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(
            p["progress"],
            json!({"done": 0, "total": 0, "fraction": 0.0})
        );

        task(&app, "a", "done").await;
        task(&app, "b", "todo").await;
        task(&app, "c", "canceled").await;
        task(&app, "d", "in_progress").await;
        let (status, _) = app
            .request(Method::PATCH, "/api/tasks/b", Some(json!({"kind": "note"})))
            .await;
        assert_eq!(status, StatusCode::OK);
        task(&app, "b2", "todo").await;
        let (_, p) = app.get("/api/projects/launch").await;
        assert_eq!(p["progress"]["done"], 1);
        assert_eq!(p["progress"]["total"], 3);

        let (_, list) = app.get("/api/projects?space=w&status=active").await;
        assert_eq!(list["projects"].as_array().unwrap().len(), 1);
        let (_, none) = app.get("/api/projects?status=done").await;
        assert_eq!(none["projects"], json!([]));

        let (status, p) = app
            .request(
                Method::PATCH,
                "/api/projects/launch",
                Some(json!({"status": "done"})),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(p["status"], "done");
    }

    #[tokio::test]
    async fn a_topic_has_no_color_until_it_is_given_one() {
        let app = TestApp::new().await;
        app.area("a").await;
        app.post(
            "/api/spaces",
            json!({"id": "w", "name": "Work", "key": "WRK"}),
        )
        .await;
        let (_, p) = app
            .post(
                "/api/projects",
                json!({"id": "launch", "space_id": "w", "name": "Launch", "areas": ["a"]}),
            )
            .await;
        assert_eq!(p["color"], "");
        for (color, want) in [
            ("teal", StatusCode::OK),
            ("beige", StatusCode::UNPROCESSABLE_ENTITY),
        ] {
            let (status, _) = app
                .request(
                    Method::PATCH,
                    "/api/projects/launch",
                    Some(json!({"color": color})),
                )
                .await;
            assert_eq!(status, want, "{color}");
        }
        let (_, p) = app.get("/api/projects/launch").await;
        assert_eq!(p["color"], "teal");
    }

    #[tokio::test]
    async fn new_rows_go_at_the_end() {
        let app = TestApp::new().await;
        app.area("a").await;
        for (id, key) in [("w", "WRK"), ("p", "PER")] {
            app.post("/api/spaces", json!({"id": id, "name": key, "key": key}))
                .await;
        }
        let pos = |v: &Value| v["position"].as_str().unwrap().to_owned();
        let (_, a) = app
            .post(
                "/api/projects",
                json!({"space_id": "w", "name": "A", "areas": ["a"]}),
            )
            .await;
        let (_, b) = app
            .post(
                "/api/projects",
                json!({"space_id": "w", "name": "B", "areas": ["a"]}),
            )
            .await;
        let (_, other) = app
            .post(
                "/api/projects",
                json!({"space_id": "p", "name": "C", "areas": ["a"]}),
            )
            .await;
        assert!(!pos(&a).is_empty() && pos(&a) < pos(&b), "{a} {b}");
        assert_eq!(pos(&other), pos(&a), "each space has its own list");
        let (_, given) = app
            .post(
                "/api/projects",
                json!({"space_id": "w", "name": "D", "position": "0", "areas": ["a"]}),
            )
            .await;
        assert_eq!(pos(&given), "0", "a position given is kept");
        let (_, spaces) = app.get("/api/spaces").await;
        let keys: Vec<&str> = spaces["spaces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["key"].as_str().unwrap())
            .collect();
        assert_eq!(keys, ["WRK", "PER"]);
    }

    #[tokio::test]
    async fn a_new_project_is_active() {
        let app = TestApp::new().await;
        app.area("a").await;
        app.post(
            "/api/spaces",
            json!({"id": "w", "name": "Work", "key": "WRK"}),
        )
        .await;
        let (_, p) = app
            .post(
                "/api/projects",
                json!({"space_id": "w", "name": "Launch", "areas": ["a"]}),
            )
            .await;
        assert_eq!(p["status"], "active", "as the web app and CLI make it");
    }

    #[tokio::test]
    async fn project_needs_a_real_space() {
        let app = TestApp::new().await;
        let (status, _) = app.post("/api/projects", json!({"name": "Launch"})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, body) = app
            .post(
                "/api/projects",
                json!({"name": "Launch", "space_id": "nope"}),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "missing_reference");
    }

    #[tokio::test]
    async fn a_topic_is_in_one_area_or_more() {
        let app = TestApp::new().await;
        app.post(
            "/api/spaces",
            json!({"id": "w", "name": "Work", "key": "WRK"}),
        )
        .await;
        for a in ["a", "b", "c"] {
            app.area(a).await;
        }
        let new = |areas: Value| json!({"id": "t", "space_id": "w", "name": "T", "areas": areas});
        for bad in [json!([]), json!("a"), json!(["nope"])] {
            let (status, out) = app.post("/api/projects", new(bad)).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{out}");
        }
        let (status, out) = app
            .post("/api/projects", json!({"space_id": "w", "name": "T"}))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(
            out["error"]["message"]
                .as_str()
                .unwrap()
                .contains("at least one area"),
            "{out}"
        );
        let (_, none) = app.get("/api/projects").await;
        assert_eq!(
            none["projects"],
            json!([]),
            "a refused topic leaves nothing"
        );

        let (status, t) = app.post("/api/projects", new(json!(["b", "a"]))).await;
        assert_eq!(status, StatusCode::CREATED, "{t}");
        assert_eq!(t["areas"], json!(["b", "a"]), "the first is the main one");
        assert_eq!(t["interest_id"], "b");

        let patch = async |body: Value| {
            app.request(Method::PATCH, "/api/projects/t", Some(body))
                .await
        };
        // Another main area, one more, one off; and back, on the same rows.
        for areas in [json!(["a", "c"]), json!(["c"]), json!(["a", "c"])] {
            let (status, t) = patch(json!({"areas": areas})).await;
            assert_eq!(status, StatusCode::OK, "{t}");
            assert_eq!(t["areas"], areas);
        }
        for bad in [
            json!({"areas": []}),
            json!({"areas": ["a"], "interest_id": "b"}),
        ] {
            let (status, out) = patch(bad).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{out}");
        }
        // Taking the main one off is fine while another holds it.
        let (status, t) = patch(json!({"interest_id": null})).await;
        assert_eq!(status, StatusCode::OK, "{t}");
        assert_eq!(t["areas"], json!(["c"]));
        let (status, out) = patch(json!({"areas": [], "name": "Gone"})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{out}");
        let (_, t) = app.get("/api/projects/t").await;
        assert_eq!(t["name"], "T", "a refused change saves nothing");

        // One from before the rule can still be edited, then sorted.
        app.loose_topic("old", "w", "Old").await;
        let edit = async |body: Value| {
            app.request(Method::PATCH, "/api/projects/old", Some(body))
                .await
        };
        let (status, t) = edit(json!({"name": "Older"})).await;
        assert_eq!((status, &t["areas"]), (StatusCode::OK, &json!([])));
        let (status, t) = edit(json!({"areas": ["a"]})).await;
        assert_eq!((status, &t["areas"]), (StatusCode::OK, &json!(["a"])));
    }
}
