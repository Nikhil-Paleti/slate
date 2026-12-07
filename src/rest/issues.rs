//! `/api/issues`. An issue is shown with its short id (WRK-12) and can be
//! fetched by it.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use rusqlite::types::Value as Sql;
use rusqlite::{Connection, OptionalExtension, Row, params_from_iter};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Fields, create, not_found, remove, update};
use crate::auth::Caller;
use crate::engine::Engine;
use crate::error::{ApiError, ApiResult};
use crate::model::{self, Entity};

pub fn routes() -> Router<Engine> {
    Router::new()
        .route("/api/issues", get(list).post(post))
        .route("/api/issues/{id}", get(one).patch(patch).delete(delete))
}

pub(crate) static SELECT: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    let (own, children, running) = (
        crate::timer::own_sql("i.id"),
        crate::timer::children_sql("i.id"),
        crate::timer::running_sql("i.id"),
    );
    format!(
        "
    SELECT i.id, i.number, s.key, i.space_id, i.project_id, i.parent_id, i.title,
           i.description, i.status, i.priority, i.labels, i.due, i.position,
           i.completed_at, i.created_at, i.updated_at,
           (SELECT count(*) FROM issues c WHERE c.parent_id = i.id AND c.deleted = 0),
           (SELECT count(*) FROM issues c
             WHERE c.parent_id = i.id AND c.deleted = 0 AND c.status = 'done'),
           (SELECT count(*) FROM checkitems k WHERE k.issue_id = i.id AND k.deleted = 0),
           (SELECT count(*) FROM checkitems k
             WHERE k.issue_id = i.id AND k.deleted = 0 AND k.done = 1),
           {own}, {children}, {running}
    FROM issues i
    LEFT JOIN spaces s ON s.id = i.space_id
    WHERE i.deleted = 0"
    )
});

pub(crate) fn to_json(r: &Row<'_>) -> rusqlite::Result<Value> {
    let number: Option<i64> = r.get(1)?;
    let key: Option<String> = r.get(2)?;
    let labels: String = r.get(10)?;
    Ok(json!({
        "id": r.get::<_, String>(0)?,
        "number": number,
        "identifier": match (key, number) {
            (Some(k), Some(n)) if !k.is_empty() => Some(format!("{k}-{n}")),
            _ => None,
        },
        "space_id": r.get::<_, Option<String>>(3)?,
        "project_id": r.get::<_, Option<String>>(4)?,
        "parent_id": r.get::<_, Option<String>>(5)?,
        "title": r.get::<_, String>(6)?,
        "description": r.get::<_, String>(7)?,
        "status": r.get::<_, String>(8)?,
        "priority": r.get::<_, i64>(9)?,
        "labels": serde_json::from_str::<Value>(&labels).unwrap_or_else(|_| json!([])),
        "due": r.get::<_, Option<String>>(11)?,
        "position": r.get::<_, String>(12)?,
        "completed_at": r.get::<_, Option<i64>>(13)?,
        "created_at": r.get::<_, i64>(14)?,
        "updated_at": r.get::<_, i64>(15)?,
        "sub_issues": { "total": r.get::<_, i64>(16)?, "done": r.get::<_, i64>(17)? },
        "checklist": { "total": r.get::<_, i64>(18)?, "done": r.get::<_, i64>(19)? },
        "time": {
            "own_ms": r.get::<_, i64>(20)?,
            "total_ms": r.get::<_, i64>(20)? + r.get::<_, i64>(21)?,
            "running": r.get::<_, bool>(22)?,
        },
    }))
}

// Every sort ends on the issue number, so ties come back in a stable order.

/// Finds an issue by id or by its short id (WRK-12, case-insensitive). A
/// short id only names an issue in a live space: a deleted space's key can
/// be taken by a new one, whose WRK-1 is a different issue.
pub(crate) fn read(c: &Connection, id_or_key: &str) -> rusqlite::Result<Option<Value>> {
    if let Some((key, n)) = parse_identifier(id_or_key) {
        let found = c
            .query_row(
                &format!(
                    "{} AND i.number = ?1 AND upper(s.key) = ?2 AND s.deleted = 0",
                    *SELECT
                ),
                rusqlite::params![n, key],
                to_json,
            )
            .optional()?;
        if found.is_some() {
            return Ok(found);
        }
    }
    c.query_row(&format!("{} AND i.id = ?1", *SELECT), [id_or_key], to_json)
        .optional()
}

fn parse_identifier(s: &str) -> Option<(String, i64)> {
    let (key, n) = s.rsplit_once('-')?;
    let n: i64 = n.parse().ok().filter(|n| *n > 0)?;
    let key = key.to_ascii_uppercase();
    (1..=5).contains(&key.len()).then_some((key, n))
}

#[derive(Debug, Default, Deserialize)]
pub struct ListQuery {
    /// Leave out for the All view across spaces.
    pub space: Option<String>,
    /// Only these spaces (an agent limited to some spaces). Not a query
    /// parameter.
    #[serde(skip)]
    pub spaces: Option<Vec<String>>,
    /// One status or several, comma separated: `todo,in_progress`.
    pub status: Option<String>,
    pub project: Option<String>,
    pub label: Option<String>,
    pub priority: Option<i64>,
    /// A parent id for its sub-issues, or `none` for top-level issues only.
    pub parent: Option<String>,
    /// Due on or before this date (YYYY-MM-DD).
    pub due_before: Option<String>,
    /// Words that must all appear in the title, case-insensitive.
    pub q: Option<String>,
    /// `priority` (default: urgent first, no priority last), `manual`
    /// (board position), `updated`, `created` or `due`.
    pub sort: Option<String>,
    pub limit: Option<i64>,
}

/// Most issues one list returns.
pub const MAX_LIST: i64 = 5000;

pub(crate) fn list_sql(q: &ListQuery) -> Result<(String, Vec<Sql>), ApiError> {
    let mut sql = SELECT.clone();
    // A deleted space's issues stay out of every list, All included.
    sql.push_str(" AND coalesce(s.deleted, 0) = 0");
    let mut args: Vec<Sql> = Vec::new();
    let mut arg = |sql: &mut String, clause: &str, v: Sql| {
        args.push(v);
        sql.push_str(&clause.replace('?', &format!("?{}", args.len())));
    };
    if let Some(space) = &q.space {
        arg(&mut sql, " AND i.space_id = ?", Sql::Text(space.clone()));
    }
    if let Some(spaces) = &q.spaces {
        sql.push_str(" AND i.space_id IN (''");
        for s in spaces {
            arg(&mut sql, ",?", Sql::Text(s.clone()));
        }
        sql.push(')');
    }
    if let Some(statuses) = &q.status {
        let list: Vec<&str> = statuses
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if let Some(bad) = list.iter().find(|s| !model::ISSUE_STATUSES.contains(s)) {
            return Err(ApiError::BadRequest(format!(
                "unknown status {bad:?}; use {}",
                model::ISSUE_STATUSES.join(", ")
            )));
        }
        sql.push_str(" AND i.status IN (");
        for (n, s) in list.iter().enumerate() {
            if n > 0 {
                sql.push(',');
            }
            arg(&mut sql, "?", Sql::Text((*s).to_owned()));
        }
        sql.push(')');
    }
    if let Some(project) = &q.project {
        arg(
            &mut sql,
            " AND i.project_id = ?",
            Sql::Text(project.clone()),
        );
    }
    if let Some(label) = &q.label {
        arg(
            &mut sql,
            " AND EXISTS (SELECT 1 FROM json_each(i.labels) WHERE value = ?)",
            Sql::Text(label.clone()),
        );
    }
    if let Some(p) = q.priority {
        arg(&mut sql, " AND i.priority = ?", Sql::Integer(p));
    }
    match q.parent.as_deref() {
        None => {}
        Some("none") => sql.push_str(" AND i.parent_id IS NULL"),
        Some(parent) => arg(
            &mut sql,
            " AND i.parent_id = ?",
            Sql::Text(parent.to_owned()),
        ),
    }
    if let Some(due) = &q.due_before {
        if !model::valid_date(due) {
            return Err(ApiError::BadRequest("due_before must be YYYY-MM-DD".into()));
        }
        arg(
            &mut sql,
            " AND i.due IS NOT NULL AND i.due <= ?",
            Sql::Text(due.clone()),
        );
    }
    for word in q.q.as_deref().unwrap_or("").split_whitespace() {
        let escaped = word
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        arg(
            &mut sql,
            " AND i.title LIKE ? ESCAPE '\\'",
            Sql::Text(format!("%{escaped}%")),
        );
    }
    sql.push_str(match q.sort.as_deref().unwrap_or("priority") {
        "priority" => " ORDER BY (i.priority = 0), i.priority, i.position, i.created_at, i.number",
        "manual" => " ORDER BY i.position, i.created_at, i.number",
        "updated" => " ORDER BY i.updated_at DESC, i.number",
        "created" => " ORDER BY i.created_at DESC, i.number DESC",
        "due" => " ORDER BY (i.due IS NULL), i.due, i.priority = 0, i.priority, i.number",
        other => {
            return Err(ApiError::BadRequest(format!(
                "unknown sort {other:?}; use priority, manual, updated, created or due"
            )));
        }
    });
    let limit = q.limit.unwrap_or(MAX_LIST).clamp(1, MAX_LIST);
    arg(&mut sql, " LIMIT ?", Sql::Integer(limit));
    Ok((sql, args))
}

/// `GET /api/issues` with optional filters; see [`ListQuery`].
async fn list(State(engine): State<Engine>, Query(q): Query<ListQuery>) -> ApiResult<Json<Value>> {
    let (sql, args) = list_sql(&q)?;
    let issues = engine
        .db
        .call(move |c| {
            let mut stmt = c.prepare_cached(&sql)?;
            let rows = stmt
                .query_map(params_from_iter(args), to_json)?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
        .await?;
    Ok(Json(json!({ "issues": issues })))
}

/// `GET /api/issues/{id or WRK-12}`, with its sub-issues, checklist and
/// time entries.
async fn one(State(engine): State<Engine>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let issue = engine
        .db
        .call(move |c| {
            let Some(mut issue) = read(c, &id)? else {
                return Ok(None);
            };
            let mut stmt = c.prepare_cached(&format!(
                "{} AND i.parent_id = ?1 ORDER BY i.position, i.created_at, i.number",
                *SELECT
            ))?;
            let children = stmt
                .query_map([issue["id"].as_str().unwrap_or_default()], to_json)?
                .collect::<Result<Vec<_>, _>>()?;
            issue["children"] = Value::Array(children);
            let items = crate::checklist::items(c, issue["id"].as_str().unwrap_or_default())?;
            issue["checklist_items"] = Value::Array(items);
            let entries = crate::timer::entries(c, issue["id"].as_str().unwrap_or_default())?;
            issue["time_entries"] = Value::Array(entries);
            Ok(Some(issue))
        })
        .await?;
    issue.map(Json).ok_or_else(|| not_found(Entity::Issue))
}

async fn fetch(engine: &Engine, id: String) -> ApiResult<Json<Value>> {
    engine
        .db
        .call(move |c| Ok(read(c, &id)?))
        .await?
        .map(Json)
        .ok_or_else(|| not_found(Entity::Issue))
}

/// Turns a short id (WRK-12) into the issue's id.
pub(crate) async fn resolve(engine: &Engine, id_or_key: String) -> ApiResult<String> {
    let found = engine.db.call(move |c| Ok(read(c, &id_or_key)?)).await?;
    found
        .and_then(|i| i["id"].as_str().map(str::to_owned))
        .ok_or_else(|| not_found(Entity::Issue))
}

/// `POST /api/issues` with `space_id` and `title`; everything else is
/// optional. The new issue's short id comes back in `identifier`.
async fn post(
    State(engine): State<Engine>,
    caller: Caller,
    Json(body): Json<Fields>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let defaults = [
        ("description", json!("")),
        ("status", json!("todo")),
        ("priority", json!(0)),
        ("labels", json!([])),
        ("due", Value::Null),
        ("project_id", Value::Null),
        ("parent_id", Value::Null),
        ("position", json!("")),
        ("deleted", json!(false)),
    ];
    let id = create(
        &engine,
        caller.author(),
        Entity::Issue,
        body,
        &defaults,
        &["space_id", "title"],
    )
    .await?;
    Ok((StatusCode::CREATED, fetch(&engine, id).await?))
}

/// `PATCH /api/issues/{id or WRK-12}` with the fields to change.
async fn patch(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
    Json(body): Json<Fields>,
) -> ApiResult<Json<Value>> {
    let id = resolve(&engine, id).await?;
    update(&engine, caller.author(), Entity::Issue, id.clone(), body).await?;
    fetch(&engine, id).await
}

/// `DELETE /api/issues/{id or WRK-12}`. Sub-issues stay; they just lose
/// their parent from view.
async fn delete(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let id = resolve(&engine, id).await?;
    remove(&engine, caller.author(), Entity::Issue, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use crate::hlc::{self, Hlc};
    use crate::testutil::TestApp;
    use axum::http::StatusCode;
    use serde_json::{Value, json};

    /// Seeds data through sync; the issue write API lands in the next PR.
    async fn seed(app: &TestApp, rows: &[(&str, &str, Value)]) {
        let now = hlc::wall_ms();
        let changes: Vec<Value> = rows
            .iter()
            .enumerate()
            .map(|(n, (entity, id, fields))| (n, entity, id, fields))
            .flat_map(|(n, entity, id, fields)| {
                fields.as_object().unwrap().iter().enumerate().map(move |(m, (f, v))| {
                    let hlc = Hlc { ms: now, counter: (n * 20 + m) as u32, node: "mac".into() };
                    json!({"entity": entity, "id": id, "field": f, "value": v, "hlc": hlc.to_string()})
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
        let (status, body) = app.get(&format!("/api/issues{query}")).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["issues"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["id"].as_str().unwrap().to_owned())
            .collect()
    }

    async fn setup() -> TestApp {
        let app = TestApp::new().await;
        seed(&app, &[
            ("space", "w", json!({"name": "Work", "key": "WRK"})),
            ("space", "p", json!({"name": "Personal", "key": "PER"})),
            ("label", "bug", json!({"name": "bug"})),
            ("project", "launch", json!({"space_id": "w", "name": "Launch"})),
            ("issue", "a", json!({"space_id": "w", "title": "Fix login bug", "priority": 1, "labels": ["bug"], "project_id": "launch", "position": "b"})),
            ("issue", "b", json!({"space_id": "w", "title": "Write launch post", "status": "in_progress", "priority": 3, "due": "2026-12-10", "project_id": "launch", "position": "a"})),
            ("issue", "c", json!({"space_id": "p", "title": "Buy groceries", "due": "2026-12-07"})),
            ("issue", "a1", json!({"space_id": "w", "title": "Reproduce login bug", "parent_id": "a", "status": "done"})),
            ("issue", "gone", json!({"space_id": "p", "title": "Old", "deleted": true})),
        ])
        .await;
        app
    }

    #[tokio::test]
    async fn filters() {
        let app = setup().await;
        assert_eq!(
            ids(&app, "").await,
            ["a", "b", "c", "a1"],
            "All view, by priority"
        );
        assert_eq!(ids(&app, "?space=p").await, ["c"]);
        assert_eq!(ids(&app, "?space=w&parent=none").await, ["a", "b"]);
        assert_eq!(ids(&app, "?parent=a").await, ["a1"]);
        assert_eq!(ids(&app, "?status=in_progress,done").await, ["b", "a1"]);
        assert_eq!(ids(&app, "?label=bug").await, ["a"]);
        assert_eq!(ids(&app, "?project=launch&sort=manual").await, ["b", "a"]);
        assert_eq!(ids(&app, "?priority=1").await, ["a"]);
        assert_eq!(ids(&app, "?due_before=2026-12-08").await, ["c"]);
        assert_eq!(ids(&app, "?sort=due").await, ["c", "b", "a", "a1"]);
        assert_eq!(ids(&app, "?q=LOGIN%20bug").await, ["a", "a1"]);
        assert_eq!(ids(&app, "?q=100%25").await, Vec::<String>::new());
        assert_eq!(ids(&app, "?limit=1").await, ["a"]);
    }

    #[tokio::test]
    async fn bad_filters() {
        let app = setup().await;
        for q in ["?status=doing", "?sort=random", "?due_before=soon"] {
            let (status, _) = app.get(&format!("/api/issues{q}")).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{q}");
        }
    }

    #[tokio::test]
    async fn create_edit_delete() {
        let app = setup().await;
        let (status, new) = app
            .post(
                "/api/issues",
                json!({"space_id": "p", "title": "Book dentist", "due": "2026-12-20"}),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{new}");
        assert_eq!(new["identifier"], "PER-3");
        assert_eq!(new["status"], "todo");
        assert_eq!(new["labels"], json!([]));

        let (status, edited) = app
            .request(
                axum::http::Method::PATCH,
                "/api/issues/per-3",
                Some(json!({"status": "done", "priority": 2})),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(edited["status"], "done");
        assert!(edited["completed_at"].is_i64());

        let (status, _) = app
            .request(axum::http::Method::DELETE, "/api/issues/PER-3", None)
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, _) = app.get("/api/issues/PER-3").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn write_rules_apply() {
        let app = setup().await;
        let (status, _) = app.post("/api/issues", json!({"title": "No space"})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        let (status, body) = app
            .post(
                "/api/issues",
                json!({"space_id": "w", "title": "Too deep", "parent_id": "a1"}),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "sub_issue_depth");

        let (status, body) = app
            .request(
                axum::http::Method::PATCH,
                "/api/issues/b",
                Some(json!({"title": "ok", "priority": 7})),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "invalid_value");
        let (_, b) = app.get("/api/issues/b").await;
        assert_eq!(
            b["title"], "Write launch post",
            "the whole patch rolled back"
        );

        let (status, body) = app
            .request(
                axum::http::Method::PATCH,
                "/api/issues/b",
                Some(json!({"number": 99})),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "read_only");
    }

    #[tokio::test]
    async fn get_by_id_or_short_id_with_children() {
        let app = setup().await;
        let (_, a) = app.get("/api/issues/a").await;
        assert_eq!(a["identifier"], "WRK-1");
        assert_eq!(a["labels"], json!(["bug"]));
        assert_eq!(a["sub_issues"], json!({"total": 1, "done": 1}));
        assert_eq!(a["children"][0]["id"], "a1");

        let (status, by_key) = app.get("/api/issues/wrk-1").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(by_key["id"], "a");
        let (_, per) = app.get("/api/issues/PER-1").await;
        assert_eq!(per["id"], "c", "each space counts from 1");
        let (status, _) = app.get("/api/issues/PER-9").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _) = app.get("/api/issues/gone").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn short_id_skips_deleted_spaces() {
        let app = setup().await;
        let (status, _) = app
            .request(axum::http::Method::DELETE, "/api/spaces/w", None)
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        seed(
            &app,
            &[
                ("space", "w2", json!({"name": "Work", "key": "WRK"})),
                ("issue", "n", json!({"space_id": "w2", "title": "New work"})),
            ],
        )
        .await;

        let (status, one) = app.get("/api/issues/WRK-1").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(one["id"], "n", "the live space's WRK-1");
        let (status, _) = app.get("/api/issues/WRK-2").await;
        assert_eq!(
            status,
            StatusCode::NOT_FOUND,
            "only the deleted space had a WRK-2"
        );
    }

    #[tokio::test]
    async fn lists_leave_out_deleted_spaces() {
        let app = setup().await;
        let (_, before) = app.get("/api/issues").await;
        let count = before["issues"].as_array().unwrap().len();
        let in_w = |v: &serde_json::Value| {
            v["issues"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|i| i["space_id"] == "w")
                .count()
        };
        let gone = in_w(&before);
        assert!(gone > 0);
        app.request(axum::http::Method::DELETE, "/api/spaces/w", None)
            .await;

        let (_, after) = app.get("/api/issues").await;
        assert_eq!(in_w(&after), 0);
        assert_eq!(after["issues"].as_array().unwrap().len(), count - gone);
        let (_, only) = app.get("/api/issues?space=w").await;
        assert_eq!(only["issues"], json!([]));
    }
}
