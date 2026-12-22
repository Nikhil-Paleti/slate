//! `/api/tasks`. A task is shown with its short id (WRK-12) and can be
//! fetched by it.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use rusqlite::types::Value as Sql;
use rusqlite::{Connection, OptionalExtension, Row, params_from_iter};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Fields, insert_in, not_found, prepare, remove, update};
use crate::auth::Caller;
use crate::engine::Engine;
use crate::error::{ApiError, ApiResult};
use crate::model::{self, Entity};

pub fn routes() -> Router<Engine> {
    Router::new()
        .route("/api/tasks", get(list).post(post))
        .route("/api/tasks/{id}", get(one).patch(patch).delete(delete))
        .route("/api/tasks/{id}/agent-changes", get(agent_changes))
}

pub(crate) static SELECT: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    let (own, children, running, archived, areas) = (
        crate::timer::own_sql("i.id"),
        crate::timer::children_sql("i.id"),
        crate::timer::running_sql("i.id"),
        crate::archive::task_sql("i"),
        crate::areas::task_all("i"),
    );
    format!(
        "
    SELECT i.id, i.number, s.key AS space_key, i.space_id, i.project_id, i.parent_id,
           i.title, i.description, i.status, i.priority, i.labels, i.due, i.position,
           i.completed_at, i.created_at, i.updated_at,
           (SELECT count(*) FROM tasks c WHERE c.parent_id = i.id AND c.deleted = 0)
             AS subtasks_total,
           (SELECT count(*) FROM tasks c
             WHERE c.parent_id = i.id AND c.deleted = 0 AND c.status = 'done')
             AS subtasks_done,
           (SELECT count(*) FROM checkitems k WHERE k.task_id = i.id AND k.deleted = 0)
             AS checklist_total,
           (SELECT count(*) FROM checkitems k
             WHERE k.task_id = i.id AND k.deleted = 0 AND k.done = 1) AS checklist_done,
           {own} AS own_ms, {children} AS children_ms, {running} AS running,
           i.interest_id, i.estimate, i.do_on, i.kind, i.do_at,
           i.archived_at, i.closed_at, {archived} AS archived, {areas} AS areas
    FROM tasks i
    LEFT JOIN spaces s ON s.id = i.space_id
    WHERE i.deleted = 0"
    )
});

/// A row of [`SELECT`] as the API shows it. Columns are read by name, so
/// adding one to the query can't shift the others.
pub(crate) fn to_json(r: &Row<'_>) -> rusqlite::Result<Value> {
    let number: Option<i64> = r.get("number")?;
    let key: Option<String> = r.get("space_key")?;
    let labels: String = r.get("labels")?;
    let own_ms: i64 = r.get("own_ms")?;
    Ok(json!({
        "id": r.get::<_, String>("id")?,
        "number": number,
        "identifier": match (key, number) {
            (Some(k), Some(n)) if !k.is_empty() => Some(format!("{k}-{n}")),
            _ => None,
        },
        "space_id": r.get::<_, Option<String>>("space_id")?,
        "project_id": r.get::<_, Option<String>>("project_id")?,
        "parent_id": r.get::<_, Option<String>>("parent_id")?,
        "title": r.get::<_, String>("title")?,
        "description": r.get::<_, String>("description")?,
        "status": r.get::<_, String>("status")?,
        "priority": r.get::<_, i64>("priority")?,
        "labels": serde_json::from_str::<Value>(&labels).unwrap_or_else(|_| json!([])),
        "due": r.get::<_, Option<String>>("due")?,
        "position": r.get::<_, String>("position")?,
        "completed_at": r.get::<_, Option<i64>>("completed_at")?,
        "created_at": r.get::<_, i64>("created_at")?,
        "updated_at": r.get::<_, i64>("updated_at")?,
        "subtasks": {
            "total": r.get::<_, i64>("subtasks_total")?,
            "done": r.get::<_, i64>("subtasks_done")?,
        },
        "checklist": {
            "total": r.get::<_, i64>("checklist_total")?,
            "done": r.get::<_, i64>("checklist_done")?,
        },
        "time": {
            "own_ms": own_ms,
            "total_ms": own_ms + r.get::<_, i64>("children_ms")?,
            "running": r.get::<_, bool>("running")?,
        },
        "interest_id": r.get::<_, Option<String>>("interest_id")?,
        "areas": super::json_text(r, "areas")?,
        "estimate": r.get::<_, Option<i64>>("estimate")?,
        "do_on": r.get::<_, Option<String>>("do_on")?,
        "kind": r.get::<_, String>("kind")?,
        "do_at": r.get::<_, Option<String>>("do_at")?,
        "archived_at": r.get::<_, Option<i64>>("archived_at")?,
        "closed_at": r.get::<_, Option<i64>>("closed_at")?,
        "archived": r.get::<_, bool>("archived")?,
    }))
}

// Every sort ends on the task number, so ties come back in a stable order.

/// Finds a task by id or by its short id (WRK-12, case-insensitive). A
/// short id only names a task in a live space: a deleted space's key can
/// be taken by a new one, whose WRK-1 is a different task. A task that
/// moved to another space is still found by the id it had before.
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
        let moved = c
            .query_row(
                &format!(
                    "{} AND i.id = (SELECT f.task_id FROM task_former_ids f
                       JOIN spaces fs ON fs.id = f.space_id
                       WHERE f.number = ?1 AND upper(fs.key) = ?2 AND fs.deleted = 0)",
                    *SELECT
                ),
                rusqlite::params![n, key],
                to_json,
            )
            .optional()?;
        if moved.is_some() {
            return Ok(moved);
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
    /// Tasks in this interest: their own or their project's.
    pub interest: Option<String>,
    /// `true` for the space's Inbox: tasks with no project and no interest.
    pub inbox: Option<bool>,
    pub label: Option<String>,
    pub priority: Option<i64>,
    /// A parent id for its subtasks, or `none` for top-level tasks only.
    pub parent: Option<String>,
    /// Due on or before this date (YYYY-MM-DD).
    pub due_before: Option<String>,
    /// Due on or after this date (YYYY-MM-DD).
    pub due_after: Option<String>,
    /// Set to work on on or before this date (YYYY-MM-DD).
    pub do_on_before: Option<String>,
    /// Set to work on on or after this date (YYYY-MM-DD).
    pub do_on_after: Option<String>,
    /// Only tasks with no estimate (`true`) or only with one (`false`).
    pub unestimated: Option<bool>,
    /// Words that must all appear in the title or description, each as a
    /// word or the start of one; quoted words as a phrase.
    pub q: Option<String>,
    /// `task` (the default: notes stay out), `note` for notes only, or
    /// `all` for both.
    pub kind: Option<String>,
    /// `exclude` (the default: archived work stays out), `only` or
    /// `include`. Work is archived when it is, or its project, parent task
    /// or interest is.
    pub archived: Option<String>,
    /// `priority` (default: urgent first, no priority last), `manual`
    /// (board position), `updated`, `created` or `due`.
    pub sort: Option<String>,
    pub limit: Option<i64>,
}

/// Most tasks one list returns.
pub const MAX_LIST: i64 = 5000;

pub(crate) fn list_sql(q: &ListQuery) -> Result<(String, Vec<Sql>), ApiError> {
    let mut sql = SELECT.clone();
    // A deleted space's tasks stay out of every list, All included.
    sql.push_str(" AND coalesce(s.deleted, 0) = 0");
    let mut args: Vec<Sql> = Vec::new();
    let mut arg = |sql: &mut String, clause: &str, v: Sql| {
        args.push(v);
        sql.push_str(&clause.replace('?', &format!("?{}", args.len())));
    };
    match q.kind.as_deref().unwrap_or("task") {
        "all" => {}
        kind if model::TASK_KINDS.contains(&kind) => {
            arg(&mut sql, " AND i.kind = ?", Sql::Text(kind.to_owned()))
        }
        other => {
            return Err(ApiError::BadRequest(format!(
                "unknown kind {other:?}; use task, note or all"
            )));
        }
    }
    let show = crate::archive::Show::parse(q.archived.as_deref()).map_err(ApiError::BadRequest)?;
    sql.push_str(&show.clause(&crate::archive::task_sql("i")));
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
        if let Some(bad) = list.iter().find(|s| !model::TASK_STATUSES.contains(s)) {
            return Err(ApiError::BadRequest(format!(
                "unknown status {bad:?}; use {}",
                model::TASK_STATUSES.join(", ")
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
    if let Some(interest) = &q.interest {
        arg(
            &mut sql,
            &format!(" AND {}", crate::areas::task_in("i", "?")),
            Sql::Text(interest.clone()),
        );
    }
    if let Some(inbox) = q.inbox {
        sql.push_str(&format!(
            " AND {} = {}",
            crate::areas::task_loose("i"),
            i64::from(inbox)
        ));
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
    // Date ranges: each bound keeps tasks that have that date, within it.
    for (name, day, cond) in [
        (
            "due_before",
            &q.due_before,
            " AND i.due IS NOT NULL AND i.due <= ?",
        ),
        (
            "due_after",
            &q.due_after,
            " AND i.due IS NOT NULL AND i.due >= ?",
        ),
        (
            "do_on_before",
            &q.do_on_before,
            " AND i.do_on IS NOT NULL AND i.do_on <= ?",
        ),
        (
            "do_on_after",
            &q.do_on_after,
            " AND i.do_on IS NOT NULL AND i.do_on >= ?",
        ),
    ] {
        if let Some(day) = day {
            if !model::valid_date(day) {
                return Err(ApiError::BadRequest(format!("{name} must be YYYY-MM-DD")));
            }
            arg(&mut sql, cond, Sql::Text(day.clone()));
        }
    }
    match q.unestimated {
        Some(true) => sql.push_str(" AND i.estimate IS NULL"),
        Some(false) => sql.push_str(" AND i.estimate IS NOT NULL"),
        None => {}
    }
    if let Some(fts) = crate::search::fts_query(q.q.as_deref().unwrap_or("")) {
        arg(
            &mut sql,
            " AND i.id IN (SELECT s.id FROM search JOIN search_ids s ON s.n = search.rowid
                           WHERE s.kind = 'task' AND search MATCH ?)",
            Sql::Text(format!("{{title body}} : ({fts})")),
        );
    }
    sql.push_str(match q.sort.as_deref().unwrap_or("priority") {
        "priority" => " ORDER BY (i.priority = 0), i.priority, i.position, i.created_at, i.number",
        "manual" => " ORDER BY i.position, i.created_at, i.number",
        "updated" => " ORDER BY i.updated_at DESC, i.number",
        "created" => " ORDER BY i.created_at DESC, i.number DESC",
        "due" => " ORDER BY (i.due IS NULL), i.due, i.priority = 0, i.priority, i.number",
        "do_on" => {
            " ORDER BY (i.do_on IS NULL), i.do_on, (i.do_at IS NULL), i.do_at, i.priority = 0, i.priority, i.number"
        }
        other => {
            return Err(ApiError::BadRequest(format!(
                "unknown sort {other:?}; use priority, manual, updated, created, due or do_on"
            )));
        }
    });
    let limit = q.limit.unwrap_or(MAX_LIST).clamp(1, MAX_LIST);
    arg(&mut sql, " LIMIT ?", Sql::Integer(limit));
    Ok((sql, args))
}

/// `GET /api/tasks` with optional filters; see [`ListQuery`].
async fn list(State(engine): State<Engine>, Query(q): Query<ListQuery>) -> ApiResult<Json<Value>> {
    let (sql, args) = list_sql(&q)?;
    let tasks = engine
        .db
        .call(move |c| {
            let mut stmt = c.prepare_cached(&sql)?;
            let rows = stmt
                .query_map(params_from_iter(args), to_json)?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
        .await?;
    Ok(Json(json!({ "tasks": tasks })))
}

/// `GET /api/tasks/{id or WRK-12}`, with its subtasks, checklist, time
/// entries and links.
async fn one(State(engine): State<Engine>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let task = engine
        .db
        .call(move |c| {
            let Some(mut task) = read(c, &id)? else {
                return Ok(None);
            };
            let mut stmt = c.prepare_cached(&format!(
                "{} AND i.parent_id = ?1 ORDER BY i.position, i.created_at, i.number",
                *SELECT
            ))?;
            let children = stmt
                .query_map([task["id"].as_str().unwrap_or_default()], to_json)?
                .collect::<Result<Vec<_>, _>>()?;
            task["children"] = Value::Array(children);
            let items = crate::checklist::items(c, task["id"].as_str().unwrap_or_default())?;
            task["checklist_items"] = Value::Array(items);
            let entries = crate::timer::entries(c, task["id"].as_str().unwrap_or_default())?;
            task["time_entries"] = Value::Array(entries);
            let links = crate::links::of_task(c, task["id"].as_str().unwrap_or_default())?;
            task["links"] = Value::Array(links);
            Ok(Some(task))
        })
        .await?;
    task.map(Json).ok_or_else(|| not_found(Entity::Task))
}

async fn fetch(engine: &Engine, id: String) -> ApiResult<Json<Value>> {
    engine
        .db
        .call(move |c| Ok(read(c, &id)?))
        .await?
        .map(Json)
        .ok_or_else(|| not_found(Entity::Task))
}

/// Turns a short id (WRK-12) into the task's id.
pub(crate) async fn resolve(engine: &Engine, id_or_key: String) -> ApiResult<String> {
    let found = engine.db.call(move |c| Ok(read(c, &id_or_key)?)).await?;
    found
        .and_then(|i| i["id"].as_str().map(str::to_owned))
        .ok_or_else(|| not_found(Entity::Task))
}

/// `GET /api/tasks/{id}/agent-changes`: what agents changed on it, newest
/// first, for its history (see [`crate::agent_log`]).
async fn agent_changes(
    State(engine): State<Engine>,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let id = resolve(&engine, id).await?;
    let out = engine
        .db
        .call(move |c| Ok(crate::agent_log::read(c, &id)?))
        .await?;
    Ok(Json(out))
}

/// `POST /api/tasks` with `space_id` and `title`; everything else is
/// optional. The new task's short id comes back in `identifier`, and the
/// closed topic or area it opened again, if any, in `reopened`.
async fn post(
    State(engine): State<Engine>,
    caller: Caller,
    Json(body): Json<Fields>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let defaults = [
        ("description", json!("")),
        ("status", super::default_task_status(&body)),
        ("priority", json!(0)),
        ("labels", json!([])),
        ("due", Value::Null),
        ("estimate", Value::Null),
        ("do_on", Value::Null),
        ("do_at", Value::Null),
        ("project_id", Value::Null),
        ("parent_id", Value::Null),
        ("position", json!("")),
        ("deleted", json!(false)),
    ];
    let (id, fields) = prepare(body, &defaults, &["space_id", "title"])?;
    let new_id = id.clone();
    let reopened = engine
        .write(caller.author(), move |w| {
            insert_in(w, Entity::Task, &new_id, fields)?;
            crate::closing::reopen_home_in(w, &new_id)
        })
        .await?;
    let Json(mut task) = fetch(&engine, id).await?;
    if !reopened.is_empty() {
        task["reopened"] = json!(reopened);
    }
    Ok((StatusCode::CREATED, Json(task)))
}

/// `PATCH /api/tasks/{id or WRK-12}` with the fields to change.
async fn patch(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
    Json(body): Json<Fields>,
) -> ApiResult<Json<Value>> {
    let id = resolve(&engine, id).await?;
    update(&engine, caller.author(), Entity::Task, id.clone(), body).await?;
    fetch(&engine, id).await
}

/// `DELETE /api/tasks/{id or WRK-12}`. Subtasks stay; they just lose
/// their parent from view.
async fn delete(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let id = resolve(&engine, id).await?;
    remove(&engine, caller.author(), Entity::Task, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use crate::hlc::{self, Hlc};
    use crate::testutil::TestApp;
    use axum::http::{Method, StatusCode};
    use serde_json::{Value, json};

    /// Seeds data through sync; the task write API lands in the next PR.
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
        let (status, body) = app.get(&format!("/api/tasks{query}")).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["tasks"]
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
            ("task", "a", json!({"space_id": "w", "title": "Fix login bug", "priority": 1, "labels": ["bug"], "project_id": "launch", "position": "b"})),
            ("task", "b", json!({"space_id": "w", "title": "Write launch post", "status": "in_progress", "priority": 3, "due": "2026-12-10", "project_id": "launch", "position": "a", "estimate": 90, "do_on": "2026-12-09"})),
            ("task", "c", json!({"space_id": "p", "title": "Buy groceries", "due": "2026-12-07", "do_on": "2026-12-12"})),
            ("task", "a1", json!({"space_id": "w", "title": "Reproduce login bug", "parent_id": "a", "status": "done"})),
            ("task", "gone", json!({"space_id": "p", "title": "Old", "deleted": true})),
        ])
        .await;
        app
    }

    #[tokio::test]
    async fn tasks_and_projects_can_be_archived_and_brought_back() {
        let app = setup().await;
        let at = 1_800_000_000_000_i64;
        for (path, id) in [("tasks", "a"), ("projects", "launch")] {
            let uri = format!("/api/{path}/{id}");
            let (_, before) = app.get(&uri).await;
            assert_eq!(before["archived_at"], Value::Null, "{path} start live");
            let (status, archived) = app
                .request(Method::PATCH, &uri, Some(json!({"archived_at": at})))
                .await;
            assert_eq!(status, StatusCode::OK, "{archived}");
            assert_eq!(archived["archived_at"], at);
            let (_, back) = app
                .request(Method::PATCH, &uri, Some(json!({"archived_at": null})))
                .await;
            assert_eq!(back["archived_at"], Value::Null);
        }
    }

    #[tokio::test]
    async fn archived_work_stays_out_unless_asked() {
        let app = setup().await;
        let at = json!(1_800_000_000_000_i64);
        seed(&app, &[
            ("interest", "rl", json!({"name": "RL", "state": "archived"})),
            ("task", "r", json!({"space_id": "p", "title": "Read Sutton", "interest_id": "rl"})),
            ("task", "n", json!({"space_id": "w", "title": "Launch notes", "project_id": "launch", "kind": "note"})),
            ("task", "c", json!({"archived_at": at})),
        ])
        .await;
        assert_eq!(ids(&app, "").await, ["a", "b", "a1"]);
        assert_eq!(ids(&app, "?archived=only").await, ["c", "r"]);
        assert_eq!(
            ids(&app, "?archived=include").await,
            ["a", "b", "c", "a1", "r"]
        );
        let (_, c) = app.get("/api/tasks/c").await;
        assert_eq!(
            (c["archived"].clone(), c["archived_at"].clone()),
            (json!(true), at.clone())
        );

        // A project takes its tasks, their subtasks and its notes with it.
        seed(&app, &[("project", "launch", json!({"archived_at": at}))]).await;
        assert_eq!(ids(&app, "").await, Vec::<String>::new());
        assert_eq!(
            ids(&app, "?archived=only&kind=all").await,
            ["a", "b", "c", "a1", "r", "n"]
        );
        let (_, a1) = app.get("/api/tasks/a1").await;
        assert_eq!(
            (a1["archived"].clone(), a1["archived_at"].clone()),
            (json!(true), Value::Null)
        );
        let (_, p) = app.get("/api/projects?archived=only").await;
        assert_eq!(p["projects"][0]["id"], "launch");
        let (_, p) = app.get("/api/projects").await;
        assert_eq!(p["projects"], json!([]));

        // Bringing the project back brings what it hid, not what was
        // archived on its own.
        seed(&app, &[("project", "launch", json!({"archived_at": null}))]).await;
        assert_eq!(ids(&app, "").await, ["a", "b", "a1"]);

        // A subtask goes with its parent.
        seed(&app, &[("task", "a", json!({"archived_at": at}))]).await;
        assert_eq!(ids(&app, "").await, ["b"]);

        let (status, _) = app.get("/api/tasks?archived=maybe").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, _) = app.get("/api/projects?archived=maybe").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn lists_skip_notes_unless_asked() {
        let app = setup().await;
        seed(&app, &[(
            "task",
            "n",
            json!({"space_id": "w", "title": "Rust book", "project_id": "launch", "kind": "note"}),
        )])
        .await;
        assert_eq!(ids(&app, "").await, ["a", "b", "c", "a1"]);
        assert_eq!(ids(&app, "?kind=note").await, ["n"]);
        assert_eq!(
            ids(&app, "?kind=all&project=launch&sort=manual").await,
            ["n", "b", "a"]
        );
        let (_, n) = app.get("/api/tasks/n").await;
        assert_eq!(n["kind"], "note");
        let (_, a) = app.get("/api/tasks/a").await;
        assert_eq!(a["kind"], "task");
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
        assert_eq!(
            ids(&app, "?q=log").await,
            ["a", "a1"],
            "the start of a word"
        );
        assert_eq!(
            ids(&app, "?q=%22login%20bug%22").await,
            ["a", "a1"],
            "a phrase"
        );
        assert_eq!(ids(&app, "?limit=1").await, ["a"]);
        assert_eq!(ids(&app, "?do_on_before=2026-12-10").await, ["b"]);
        assert_eq!(ids(&app, "?do_on_after=2026-12-09").await, ["b", "c"]);
        assert_eq!(ids(&app, "?do_on_after=2026-12-10").await, ["c"]);
        assert_eq!(
            ids(&app, "?do_on_after=2026-12-09&do_on_before=2026-12-10").await,
            ["b"]
        );
        assert_eq!(
            ids(&app, "?due_after=2026-12-07&sort=due").await,
            ["c", "b"]
        );
        assert_eq!(ids(&app, "?due_after=2026-12-08").await, ["b"]);
        assert_eq!(
            ids(&app, "?due_after=2026-12-08&due_before=2026-12-08").await,
            Vec::<String>::new()
        );
        assert_eq!(ids(&app, "?sort=do_on").await, ["b", "c", "a", "a1"]);
        assert_eq!(ids(&app, "?unestimated=false").await, ["b"]);
        assert_eq!(ids(&app, "?unestimated=true&space=w").await, ["a", "a1"]);
        let (_, b) = app.get("/api/tasks/b").await;
        assert_eq!(
            (b["estimate"].clone(), b["do_on"].clone()),
            (json!(90), json!("2026-12-09"))
        );
        let (_, a) = app.get("/api/tasks/a").await;
        assert_eq!(
            (a["estimate"].clone(), a["do_on"].clone()),
            (json!(null), json!(null))
        );
        assert_eq!(a["do_at"], json!(null));
    }

    #[tokio::test]
    async fn a_task_can_be_planned_for_a_time_of_day() {
        let app = TestApp::new().await;
        app.post(
            "/api/spaces",
            json!({"id": "w", "name": "Work", "key": "WRK"}),
        )
        .await;
        let (status, t) = app
            .post(
                "/api/tasks",
                json!({"space_id": "w", "title": "Call the dentist", "do_on": "2026-12-21", "do_at": "10:00"}),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(t["do_at"], "10:00");
        app.post(
            "/api/tasks",
            json!({"id": "late", "space_id": "w", "title": "Late one", "do_on": "2026-12-21", "do_at": "16:30"}),
        )
        .await;
        app.post(
            "/api/tasks",
            json!({"id": "loose", "space_id": "w", "title": "Any time", "do_on": "2026-12-21"}),
        )
        .await;
        let (_, list) = app.get("/api/tasks?sort=do_on").await;
        let titles: Vec<&str> = list["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["title"].as_str().unwrap())
            .collect();
        assert_eq!(titles, ["Call the dentist", "Late one", "Any time"]);

        let (status, e) = app
            .request(
                Method::PATCH,
                "/api/tasks/WRK-1",
                Some(json!({"do_at": "10am"})),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(e["error"]["code"], "invalid_value");
        let (_, t) = app
            .request(
                Method::PATCH,
                "/api/tasks/WRK-1",
                Some(json!({"do_at": null})),
            )
            .await;
        assert_eq!(t["do_at"], json!(null));

        // A time needs a day: refused alone, and gone with its day.
        let (status, e) = app
            .post(
                "/api/tasks",
                json!({"space_id": "w", "title": "No day", "do_at": "09:00"}),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{e}");
        assert!(
            e["error"]["message"].as_str().unwrap().contains("do_on"),
            "{e}"
        );
        let (status, _) = app
            .request(
                Method::PATCH,
                "/api/tasks/late",
                Some(json!({"do_on": null, "do_at": "09:00"})),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (_, t) = app
            .request(
                Method::PATCH,
                "/api/tasks/late",
                Some(json!({"do_on": null})),
            )
            .await;
        assert_eq!((&t["do_on"], &t["do_at"]), (&json!(null), &json!(null)));
        let (status, _) = app
            .request(
                Method::PATCH,
                "/api/tasks/late",
                Some(json!({"do_at": "09:00"})),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn filters_by_interest_through_the_project() {
        let app = setup().await;
        seed(
            &app,
            &[
                ("interest", "k", json!({"name": "Kernels"})),
                ("interest", "j", json!({"name": "Japanese"})),
                ("project", "launch", json!({"interest_id": "k"})),
                ("task", "c", json!({"interest_id": "j"})),
            ],
        )
        .await;
        assert_eq!(ids(&app, "?interest=k&sort=manual").await, ["b", "a"]);
        assert_eq!(ids(&app, "?interest=j").await, ["c"]);
        assert_eq!(ids(&app, "?inbox=true").await, ["a1"]);
        assert_eq!(ids(&app, "?inbox=false&sort=manual").await, ["c", "b", "a"]);
    }

    #[tokio::test]
    async fn moving_out_of_a_project_and_choosing_an_interest_in_one_patch() {
        let app = setup().await;
        seed(
            &app,
            &[
                ("interest", "k", json!({"name": "Kernels"})),
                ("interest", "j", json!({"name": "Japanese"})),
                ("project", "launch", json!({"interest_id": "k"})),
            ],
        )
        .await;
        let (status, a) = app
            .request(
                axum::http::Method::PATCH,
                "/api/tasks/a",
                Some(json!({"interest_id": "j", "project_id": null})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{a}");
        assert_eq!(
            (a["project_id"].clone(), a["interest_id"].clone()),
            (json!(null), json!("j"))
        );
        let (_, b) = app
            .request(
                axum::http::Method::PATCH,
                "/api/tasks/b",
                Some(json!({"project_id": null})),
            )
            .await;
        assert_eq!(b["interest_id"], "k", "it keeps the project's");
    }

    #[tokio::test]
    async fn bad_filters() {
        let app = setup().await;
        for q in [
            "?status=doing",
            "?sort=random",
            "?due_before=soon",
            "?do_on_before=fri",
            "?due_after=2026-13-01",
            "?do_on_after=today",
            "?kind=idea",
        ] {
            let (status, _) = app.get(&format!("/api/tasks{q}")).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{q}");
        }
    }

    #[tokio::test]
    async fn todo_and_in_progress_need_an_estimate() {
        let app = setup().await;
        let (status, body) = app
            .post(
                "/api/tasks",
                json!({"space_id": "w", "title": "Profile", "status": "todo"}),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(
            body["error"]["message"]
                .as_str()
                .unwrap()
                .contains("needs an estimate"),
            "{body}"
        );
        let (status, new) = app
            .post(
                "/api/tasks",
                json!({"space_id": "w", "title": "Profile", "estimate": 60}),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(new["status"], "todo", "an estimate starts it in Todo");

        let patch = |id: &'static str, body: Value| {
            let app = &app;
            async move {
                app.request(
                    axum::http::Method::PATCH,
                    &format!("/api/tasks/{id}"),
                    Some(body),
                )
                .await
            }
        };
        let (status, _) = patch("a", json!({"status": "in_progress"})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "a has no estimate");
        let (_, a) = app.get("/api/tasks/a").await;
        assert_eq!(a["status"], "todo", "nothing was saved");
        let (status, a) = patch("a", json!({"status": "in_progress", "estimate": 30})).await;
        assert_eq!(
            (status, a["status"].clone()),
            (StatusCode::OK, json!("in_progress"))
        );
        let (status, _) = patch("a", json!({"estimate": null})).await;
        assert_eq!(
            status,
            StatusCode::BAD_REQUEST,
            "can't clear it while in progress"
        );
        let (status, _) = patch("a", json!({"status": "done", "estimate": null})).await;
        assert_eq!(status, StatusCode::OK, "done needs none");
        let (status, _) = patch("c", json!({"title": "Buy food"})).await;
        assert_eq!(
            status,
            StatusCode::OK,
            "other edits to an unestimated Todo task go through"
        );
    }

    #[tokio::test]
    async fn create_edit_delete() {
        let app = setup().await;
        let (status, new) = app
            .post(
                "/api/tasks",
                json!({"space_id": "p", "title": "Book dentist", "due": "2026-12-20"}),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{new}");
        assert_eq!(new["identifier"], "PER-3");
        assert_eq!(new["status"], "backlog", "no estimate, so Backlog");
        assert_eq!(new["labels"], json!([]));

        let (status, edited) = app
            .request(
                axum::http::Method::PATCH,
                "/api/tasks/per-3",
                Some(json!({"status": "done", "priority": 2})),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(edited["status"], "done");
        assert!(edited["completed_at"].is_i64());

        let (status, _) = app
            .request(axum::http::Method::DELETE, "/api/tasks/PER-3", None)
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, _) = app.get("/api/tasks/PER-3").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn write_rules_apply() {
        let app = setup().await;
        let (status, _) = app.post("/api/tasks", json!({"title": "No space"})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        let (status, body) = app
            .post(
                "/api/tasks",
                json!({"space_id": "w", "title": "Too deep", "parent_id": "a1"}),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "subtask_depth");

        let (status, body) = app
            .request(
                axum::http::Method::PATCH,
                "/api/tasks/b",
                Some(json!({"title": "ok", "priority": 7})),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "invalid_value");
        let (_, b) = app.get("/api/tasks/b").await;
        assert_eq!(
            b["title"], "Write launch post",
            "the whole patch rolled back"
        );

        let (status, body) = app
            .request(
                axum::http::Method::PATCH,
                "/api/tasks/b",
                Some(json!({"number": 99})),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "read_only");
    }

    #[tokio::test]
    async fn a_moved_task_keeps_its_old_short_id() {
        let app = setup().await;
        let (status, moved) = app
            .request(
                axum::http::Method::PATCH,
                "/api/tasks/WRK-1",
                Some(json!({"space_id": "p"})),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        let now = moved["identifier"].as_str().unwrap().to_owned();
        assert!(now.starts_with("PER-"), "{now}");

        let (status, old) = app.get("/api/tasks/wrk-1").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(old["id"], "a");
        assert_eq!(old["identifier"], now.as_str());
        let (_, new) = app.get(&format!("/api/tasks/{now}")).await;
        assert_eq!(new["id"], "a");

        // Moving it back gives it a new Work number; both old ids still work.
        app.request(
            axum::http::Method::PATCH,
            "/api/tasks/a",
            Some(json!({"space_id": "w"})),
        )
        .await;
        let (_, back) = app.get("/api/tasks/a").await;
        assert_ne!(back["identifier"], "WRK-1");
        for old in ["WRK-1", now.as_str()] {
            let (status, t) = app.get(&format!("/api/tasks/{old}")).await;
            assert_eq!(status, StatusCode::OK, "{old}");
            assert_eq!(t["id"], "a", "{old}");
        }
    }

    #[tokio::test]
    async fn a_move_leaves_subtasks_that_live_in_another_space() {
        let app = setup().await;
        seed(
            &app,
            &[
                ("space", "g", json!({"name": "Garden", "key": "GAR"})),
                (
                    "task",
                    "a2",
                    json!({"space_id": "p", "title": "Elsewhere", "parent_id": "a"}),
                ),
            ],
        )
        .await;
        let (status, _) = app
            .request(
                axum::http::Method::PATCH,
                "/api/tasks/a",
                Some(json!({"space_id": "g"})),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        let (_, a1) = app.get("/api/tasks/a1").await;
        assert_eq!(a1["space_id"], "g", "the subtask in Work goes along");
        let (_, a2) = app.get("/api/tasks/a2").await;
        assert_eq!(a2["space_id"], "p", "the one in Personal stays put");
    }

    #[tokio::test]
    async fn a_move_to_another_space_drops_what_belongs_to_the_old_one() {
        let app = setup().await;
        seed(
            &app,
            &[
                ("label", "ops", json!({"space_id": "w", "name": "ops"})),
                ("project", "home", json!({"space_id": "p", "name": "Home"})),
            ],
        )
        .await;
        app.request(
            axum::http::Method::PATCH,
            "/api/tasks/a",
            Some(json!({"labels": ["bug", "ops"]})),
        )
        .await;
        let (status, moved) = app
            .request(
                axum::http::Method::PATCH,
                "/api/tasks/a",
                Some(json!({"space_id": "p"})),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert!(moved["project_id"].is_null(), "Launch is a Work project");
        assert_eq!(
            moved["labels"],
            json!(["bug"]),
            "ops is Work's; bug is everywhere"
        );
        let (_, kid) = app.get("/api/tasks/a1").await;
        assert_eq!(kid["space_id"], "p", "the subtask goes too");
        assert!(kid["identifier"].as_str().unwrap().starts_with("PER-"));

        // A project in the new space, given with the move, stays.
        let (_, b) = app
            .request(
                axum::http::Method::PATCH,
                "/api/tasks/b",
                Some(json!({"space_id": "p", "project_id": "home"})),
            )
            .await;
        assert_eq!(b["project_id"], "home");
    }

    #[tokio::test]
    async fn get_by_id_or_short_id_with_children() {
        let app = setup().await;
        let (_, a) = app.get("/api/tasks/a").await;
        assert_eq!(a["identifier"], "WRK-1");
        assert_eq!(a["labels"], json!(["bug"]));
        assert_eq!(a["subtasks"], json!({"total": 1, "done": 1}));
        assert_eq!(a["children"][0]["id"], "a1");

        let (status, by_key) = app.get("/api/tasks/wrk-1").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(by_key["id"], "a");
        let (_, per) = app.get("/api/tasks/PER-1").await;
        assert_eq!(per["id"], "c", "each space counts from 1");
        let (status, _) = app.get("/api/tasks/PER-9").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _) = app.get("/api/tasks/gone").await;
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
                ("task", "n", json!({"space_id": "w2", "title": "New work"})),
            ],
        )
        .await;

        let (status, one) = app.get("/api/tasks/WRK-1").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(one["id"], "n", "the live space's WRK-1");
        let (status, _) = app.get("/api/tasks/WRK-2").await;
        assert_eq!(
            status,
            StatusCode::NOT_FOUND,
            "only the deleted space had a WRK-2"
        );
    }

    #[tokio::test]
    async fn lists_leave_out_deleted_spaces() {
        let app = setup().await;
        let (_, before) = app.get("/api/tasks").await;
        let count = before["tasks"].as_array().unwrap().len();
        let in_w = |v: &serde_json::Value| {
            v["tasks"]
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

        let (_, after) = app.get("/api/tasks").await;
        assert_eq!(in_w(&after), 0);
        assert_eq!(after["tasks"].as_array().unwrap().len(), count - gone);
        let (_, only) = app.get("/api/tasks?space=w").await;
        assert_eq!(only["tasks"], json!([]));
    }

    #[tokio::test]
    async fn a_task_or_note_can_be_in_several_areas() {
        let app = TestApp::new().await;
        app.post(
            "/api/spaces",
            json!({"id": "p", "name": "Personal", "key": "PER"}),
        )
        .await;
        for a in ["a", "b", "c"] {
            app.area(a).await;
        }
        app.post(
            "/api/projects",
            json!({"id": "t", "space_id": "p", "name": "T", "areas": ["a", "b"]}),
        )
        .await;
        let (status, i) = app
            .post(
                "/api/tasks",
                json!({"id": "i", "space_id": "p", "title": "Dig", "areas": ["b", "c"]}),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{i}");
        assert_eq!(
            (&i["areas"], &i["interest_id"]),
            (&json!(["b", "c"]), &json!("b"))
        );

        let patch = async |body: Value| {
            let (status, i) = app.request(Method::PATCH, "/api/tasks/i", Some(body)).await;
            assert_eq!(status, StatusCode::OK, "{i}");
            i
        };
        // In a topic it's in the topic's areas, and keeps the ones added by hand.
        let i = patch(json!({"project_id": "t"})).await;
        assert_eq!(i["areas"], json!(["a", "b", "c"]));
        // The topic's stay whatever is said; only its own change.
        let i = patch(json!({"areas": ["a"]})).await;
        assert_eq!(i["areas"], json!(["a", "b"]));
        let i = patch(json!({"areas": ["c", "a"]})).await;
        assert_eq!(i["areas"], json!(["a", "b", "c"]));
        // Out of the topic, it keeps the topic's main area and its own.
        let i = patch(json!({"project_id": null})).await;
        assert_eq!(i["areas"], json!(["a", "c"]));
        let i = patch(json!({"areas": []})).await;
        assert_eq!(i["areas"], json!([]), "a task can be in none");
        assert_eq!(ids(&app, "?inbox=true").await, ["i"]);

        // A note lives somewhere, and a second area is enough.
        patch(json!({"areas": ["a", "b"], "kind": "note"})).await;
        patch(json!({"interest_id": null})).await;
        let (status, out) = app
            .request(Method::PATCH, "/api/tasks/i", Some(json!({"areas": []})))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{out}");
    }
}
