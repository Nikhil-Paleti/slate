//! `/api/v2/tasks`. A task is shown with its short id (7k3m9x2q) and can be
//! fetched by it.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use rusqlite::types::Value as Sql;
use rusqlite::{Connection, OptionalExtension, Row, params_from_iter};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Fields, insert_in, not_found, prepare, remove};
use crate::auth::Caller;
use crate::engine::Engine;
use crate::error::{ApiError, ApiResult};
use crate::model::{self, Entity};

pub fn routes() -> Router<Engine> {
    Router::new()
        .route("/api/v2/tasks", get(list).post(post))
        .route("/api/v2/tasks/{id}", get(one).patch(patch).delete(delete))
        .route("/api/v2/tasks/{id}/agent-changes", get(agent_changes))
}

pub(crate) static SELECT: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    let (until, own, archived, spaces) = (
        crate::plan::until_sql("i"),
        crate::timer::own_sql("i.id"),
        crate::archive::task_sql("i"),
        crate::space_items::task_all("i"),
    );
    format!(
        "
    SELECT i.id, i.short_id, i.old_id, i.topic_id,
           i.title, i.description, i.status, i.priority, i.labels, i.due, i.position, i.notes_position,
           i.completed_at, i.created_at, i.updated_at,
           (SELECT count(*) FROM checkitems k WHERE k.task_id = i.id AND k.deleted = 0)
             AS checklist_total,
           (SELECT count(*) FROM checkitems k
             WHERE k.task_id = i.id AND k.deleted = 0 AND k.done = 1) AS checklist_done,
           {own} AS own_ms,
           i.space_id, i.estimate, i.do_on, {until} AS do_until, i.do_at,
           i.repeats, i.repeat_day, i.missed_on,
           i.archived_at, i.closed_at, {archived} AS archived, {spaces} AS spaces
    FROM tasks i
    WHERE i.deleted = 0"
    )
});

/// A row of [`SELECT`] as the API shows it. Columns are read by name, so
/// adding one to the query can't shift the others.
pub(crate) fn to_json(r: &Row<'_>) -> rusqlite::Result<Value> {
    let labels: String = r.get("labels")?;
    let own_ms: i64 = r.get("own_ms")?;
    let repeats: Option<String> = r.get("repeats")?;
    let mut task = json!({
        "id": r.get::<_, String>("id")?,
        "short_id": r.get::<_, Option<String>>("short_id")?,
        "old_id": r.get::<_, Option<String>>("old_id")?,
        "topic_id": r.get::<_, Option<String>>("topic_id")?,
        "title": r.get::<_, String>("title")?,
        "description": r.get::<_, String>("description")?,
        "status": r.get::<_, Option<String>>("status")?,
        "priority": r.get::<_, i64>("priority")?,
        "labels": serde_json::from_str::<Value>(&labels).unwrap_or_else(|_| json!([])),
        "due": r.get::<_, Option<String>>("due")?,
        "position": r.get::<_, String>("position")?,
        "notes_position": r.get::<_, String>("notes_position")?,
        "completed_at": r.get::<_, Option<i64>>("completed_at")?,
        "created_at": r.get::<_, i64>("created_at")?,
        "updated_at": r.get::<_, i64>("updated_at")?,
        "checklist": {
            "total": r.get::<_, i64>("checklist_total")?,
            "done": r.get::<_, i64>("checklist_done")?,
        },
        "time": {
            "own_ms": own_ms,
            "total_ms": own_ms,
        },
        "space_id": r.get::<_, Option<String>>("space_id")?,
        "spaces": super::json_text(r, "spaces")?,
        "estimate": r.get::<_, Option<i64>>("estimate")?,
        "do_on": r.get::<_, Option<String>>("do_on")?,
        "do_until": r.get::<_, Option<String>>("do_until")?,
        "do_at": r.get::<_, Option<String>>("do_at")?,
        "repeats": repeats.and_then(|t| serde_json::from_str::<Value>(&t).ok()),
        "repeat_day": r.get::<_, Option<String>>("repeat_day")?,
        "missed_on": r.get::<_, Option<String>>("missed_on")?,
        "archived_at": r.get::<_, Option<i64>>("archived_at")?,
        "closed_at": r.get::<_, Option<i64>>("closed_at")?,
        "archived": r.get::<_, bool>("archived")?,
        // Always empty: a `slate` command from when there were subtasks
        // reads them.
        "parent_id": null,
        "subtasks": { "total": 0, "done": 0 },
    });
    task["next_on"] = json!(crate::repeats::next_of(&task));
    Ok(task)
}

// Every sort ends on when the task was made and its id, so ties come back
// in a stable order.

/// Finds a live task by any of its ids: its row's, its short one or one
/// from before those (PER-12).
pub(crate) fn read(c: &Connection, given: &str) -> rusqlite::Result<Option<Value>> {
    let Some(id) = crate::ids::find(c, given)? else {
        return Ok(None);
    };
    c.prepare_cached(&format!("{} AND i.id = ?1", *SELECT))?
        .query_row([id], to_json)
        .optional()
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ListQuery {
    /// One status or several, comma separated: `todo,in_progress`.
    pub status: Option<String>,
    pub topic: Option<String>,
    /// Tasks in this space: their own or their topic's.
    pub space: Option<String>,
    /// `true` for the loose ones: tasks with no topic and no space.
    pub no_space: Option<bool>,
    pub label: Option<String>,
    pub priority: Option<i64>,
    /// How a command from before asks for a task's subtasks, now the ones
    /// related to it, or with `none` for the tasks under no other: all.
    pub parent: Option<String>,
    /// A task's id, for the tasks and notes related to it.
    pub related_to: Option<String>,
    /// `true` for open work with an open task in its way, `false` for
    /// everything else.
    pub blocked: Option<bool>,
    /// `true` for open work that repeats, `false` for everything else.
    pub repeating: Option<bool>,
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
    /// `true` for open work with no estimate or no day (src/plan.rs),
    /// `false` for everything else.
    pub needs_plan: Option<bool>,
    /// Words that must all appear in the title or description, each as a
    /// word or the start of one; quoted words as a phrase.
    pub q: Option<String>,
    /// `exclude` (the default, unless `status` asks for `none`), `only` or
    /// `include`.
    pub notes: Option<String>,
    /// `exclude` (the default: archived work stays out), `only` or
    /// `include`. Work is archived when it is, or its topic, parent task
    /// or space is.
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
    let mut args: Vec<Sql> = Vec::new();
    let mut arg = |sql: &mut String, clause: &str, v: Sql| {
        args.push(v);
        sql.push_str(&clause.replace('?', &format!("?{}", args.len())));
    };
    let show = crate::archive::Show::parse(q.archived.as_deref()).map_err(ApiError::BadRequest)?;
    sql.push_str(&show.clause(&crate::archive::task_sql("i")));
    let notes = match q.notes.as_deref() {
        None => None,
        Some("exclude") => Some(false),
        Some("only" | "include") => Some(true),
        Some(other) => {
            return Err(ApiError::BadRequest(format!(
                "unknown notes {other:?}; use exclude, only or include"
            )));
        }
    };
    if q.notes.as_deref() == Some("only") {
        sql.push_str(" AND i.status IS NULL");
    } else if let Some(statuses) = &q.status {
        let mut list: Vec<&str> = statuses
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        let all = list.len();
        list.retain(|s| *s != "none");
        let with_notes = list.len() < all && notes != Some(false);
        if let Some(bad) = list.iter().find(|s| !model::TASK_STATUSES.contains(s)) {
            return Err(ApiError::BadRequest(format!(
                "unknown status {bad:?}; use {}, or none for notes",
                model::TASK_STATUSES.join(", ")
            )));
        }
        sql.push_str(" AND (i.status IN (");
        for (n, s) in list.iter().enumerate() {
            if n > 0 {
                sql.push(',');
            }
            arg(&mut sql, "?", Sql::Text((*s).to_owned()));
        }
        sql.push(')');
        if with_notes {
            sql.push_str(" OR i.status IS NULL");
        }
        sql.push(')');
    } else if notes != Some(true) {
        sql.push_str(" AND i.status IS NOT NULL");
    }
    if let Some(topic) = &q.topic {
        arg(&mut sql, " AND i.topic_id = ?", Sql::Text(topic.clone()));
    }
    if let Some(space) = &q.space {
        arg(
            &mut sql,
            &format!(" AND {}", crate::space_items::task_in("i", "?")),
            Sql::Text(space.clone()),
        );
    }
    if let Some(no_space) = q.no_space {
        sql.push_str(&format!(
            " AND {} = {}",
            crate::space_items::task_loose("i"),
            i64::from(no_space)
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
        None | Some("none") => {}
        Some(parent) => arg(
            &mut sql,
            &format!(" AND {}", crate::links::related_sql("i", "?")),
            Sql::Text(parent.to_owned()),
        ),
    }
    if let Some(other) = &q.related_to {
        arg(
            &mut sql,
            &format!(" AND {}", crate::links::related_sql("i", "?")),
            Sql::Text(other.clone()),
        );
    }
    if let Some(blocked) = q.blocked {
        sql.push_str(&format!(
            " AND {} = {}",
            crate::links::blocked_sql("i"),
            i64::from(blocked)
        ));
    }
    if let Some(repeating) = q.repeating {
        sql.push_str(&format!(
            " AND (i.repeats IS NOT NULL
                   AND coalesce(i.status IN ('backlog', 'todo', 'in_progress'), 0)) = {}",
            i64::from(repeating)
        ));
    }
    // Date ranges: each bound keeps tasks that have that date, within it. A
    // task that takes several days fits when any of them does.
    let last_day = format!(" AND {} >= ?", crate::plan::last_day_sql("i"));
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
        ("do_on_after", &q.do_on_after, &*last_day),
    ] {
        if let Some(day) = day {
            if !model::valid_date(day) {
                return Err(ApiError::BadRequest(format!("{name} must be YYYY-MM-DD")));
            }
            arg(&mut sql, cond, Sql::Text(day.clone()));
        }
    }
    if let Some(missing) = q.needs_plan {
        let plan = crate::plan::missing_sql("i");
        sql.push_str(&format!(
            " AND coalesce({plan}, 0) = {}",
            i64::from(missing)
        ));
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
        "priority" => " ORDER BY (i.priority = 0), i.priority, i.position, i.created_at, i.rowid",
        "manual" => " ORDER BY i.position, i.created_at, i.rowid",
        // The Notes page's own order (mcp::order::notes reads it the same way).
        "notes" => " ORDER BY i.notes_position, i.created_at DESC, i.rowid DESC",
        "updated" => " ORDER BY i.updated_at DESC, i.rowid",
        "created" => " ORDER BY i.created_at DESC, i.rowid DESC",
        "due" => " ORDER BY (i.due IS NULL), i.due, i.priority = 0, i.priority, i.created_at, i.rowid",
        "do_on" => {
            " ORDER BY (i.do_on IS NULL), i.do_on, (i.do_at IS NULL), i.do_at, i.priority = 0, i.priority, i.created_at, i.rowid"
        }
        other => {
            return Err(ApiError::BadRequest(format!(
                "unknown sort {other:?}; use priority, manual, notes, updated, created, due or do_on"
            )));
        }
    });
    let limit = q.limit.unwrap_or(MAX_LIST).clamp(1, MAX_LIST);
    arg(&mut sql, " LIMIT ?", Sql::Integer(limit));
    Ok((sql, args))
}

/// `GET /api/v2/tasks` with optional filters; see [`ListQuery`].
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

/// `GET /api/v2/tasks/{id}`, with its checklist, time entries
/// and links.
async fn one(State(engine): State<Engine>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let task = engine
        .db
        .call(move |c| {
            let Some(mut task) = read(c, &id)? else {
                return Ok(None);
            };
            // Its subtasks, for a command from when there were any.
            task["children"] = json!([]);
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

/// Turns a short id (7k3m9x2q) into the task's id.
pub(crate) async fn resolve(engine: &Engine, id_or_key: String) -> ApiResult<String> {
    let found = engine.db.call(move |c| Ok(read(c, &id_or_key)?)).await?;
    found
        .and_then(|i| i["id"].as_str().map(str::to_owned))
        .ok_or_else(|| not_found(Entity::Task))
}

/// `GET /api/v2/tasks/{id}/agent-changes`: what agents changed on it, newest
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

/// `POST /api/v2/tasks` with `title`; everything else is
/// optional. The new task's `short_id` comes back with it, and the
/// closed topic or space it opened again, if any, in `reopened`.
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
        ("do_until", Value::Null),
        ("do_at", Value::Null),
        ("topic_id", Value::Null),
        ("parent_id", Value::Null),
        ("position", json!("")),
        ("deleted", json!(false)),
    ];
    let (id, fields) = prepare(body, &defaults, &["title"])?;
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

/// `PATCH /api/v2/tasks/{id}` with the fields to change. A note given an
/// open status opens a closed topic or space as a new task does.
async fn patch(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
    Json(body): Json<Fields>,
) -> ApiResult<Json<Value>> {
    let id = resolve(&engine, id).await?;
    let of = id.clone();
    let reopened = engine
        .write(caller.author(), move |w| {
            crate::closing::update_task_in(w, &of, body)
        })
        .await?;
    let Json(mut task) = fetch(&engine, id).await?;
    if !reopened.is_empty() {
        task["reopened"] = json!(reopened);
    }
    Ok(Json(task))
}

/// `DELETE /api/v2/tasks/{id}`.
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
            .map(|(n, (entity, id, fields))| {
                // A task that isn't a note, unless it says so.
                let mut fields = fields.clone();
                if *entity == "task" && fields.get("title").is_some() && fields.get("status").is_none() {
                    fields["status"] = json!("todo");
                }
                (n, entity, id, fields)
            })
            .flat_map(|(n, entity, id, fields)| {
                fields.as_object().unwrap().clone().into_iter().enumerate().map(move |(m, (f, v))| {
                    let hlc = Hlc { ms: now, counter: (n * 20 + m) as u32, node: "mac".into() };
                    json!({"entity": entity, "id": id, "field": f, "value": v, "hlc": hlc.to_string()})
                })
            })
            .collect();
        let (_, res) = app
            .post(
                "/api/v2/sync/push",
                json!({"client_id": "mac", "changes": changes}),
            )
            .await;
        for r in res["results"].as_array().unwrap() {
            assert_eq!(r["result"], "accepted", "{r}");
        }
    }

    async fn ids(app: &TestApp, query: &str) -> Vec<String> {
        let (status, body) = app.get(&format!("/api/v2/tasks{query}")).await;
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
            ("space", "w", json!({"name": "Work"})),
            ("space", "p", json!({"name": "Personal"})),
            ("label", "bug", json!({"name": "bug"})),
            ("topic", "launch", json!({"name": "Launch", "space_id": "w"})),
            ("task", "a", json!({"title": "Fix login bug", "priority": 1, "labels": ["bug"], "topic_id": "launch", "position": "b"})),
            ("task", "b", json!({"title": "Write launch post", "status": "in_progress", "priority": 3, "due": "2026-12-10", "topic_id": "launch", "position": "a", "estimate": 90, "do_on": "2026-12-09"})),
            ("task", "c", json!({"title": "Buy groceries", "space_id": "p", "due": "2026-12-07", "do_on": "2026-12-12"})),
            ("task", "a1", json!({"title": "Reproduce login bug", "space_id": "w", "status": "done"})),
            ("task", "gone", json!({"title": "Old", "deleted": true})),
        ])
        .await;
        app
    }

    #[tokio::test]
    async fn tasks_and_topics_can_be_archived_and_brought_back() {
        let app = setup().await;
        let at = 1_800_000_000_000_i64;
        for (path, id) in [("tasks", "a"), ("topics", "launch")] {
            let uri = format!("/api/v2/{path}/{id}");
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
        seed(
            &app,
            &[
                ("space", "rl", json!({"name": "RL", "state": "archived"})),
                (
                    "task",
                    "r",
                    json!({"title": "Read Sutton", "space_id": "rl"}),
                ),
                (
                    "task",
                    "n",
                    json!({"title": "Launch notes", "topic_id": "launch", "status": null}),
                ),
                ("task", "c", json!({"archived_at": at})),
            ],
        )
        .await;
        assert_eq!(ids(&app, "").await, ["a", "b", "a1"]);
        assert_eq!(ids(&app, "?archived=only").await, ["c", "r"]);
        assert_eq!(
            ids(&app, "?archived=include").await,
            ["a", "b", "c", "a1", "r"]
        );
        let (_, c) = app.get("/api/v2/tasks/c").await;
        assert_eq!(
            (c["archived"].clone(), c["archived_at"].clone()),
            (json!(true), at.clone())
        );

        // A topic takes its tasks and its notes with it.
        seed(&app, &[("topic", "launch", json!({"archived_at": at}))]).await;
        assert_eq!(ids(&app, "").await, ["a1"]);
        assert_eq!(
            ids(&app, "?archived=only&notes=include").await,
            ["a", "b", "c", "r", "n"]
        );
        let (_, a) = app.get("/api/v2/tasks/a").await;
        assert_eq!(
            (a["archived"].clone(), a["archived_at"].clone()),
            (json!(true), Value::Null)
        );
        let (_, p) = app.get("/api/v2/topics?archived=only").await;
        assert_eq!(p["topics"][0]["id"], "launch");
        let (_, p) = app.get("/api/v2/topics").await;
        assert_eq!(p["topics"], json!([]));

        // Bringing the topic back brings what it hid, not what was
        // archived on its own.
        seed(&app, &[("topic", "launch", json!({"archived_at": null}))]).await;
        assert_eq!(ids(&app, "").await, ["a", "b", "a1"]);

        let (status, _) = app.get("/api/v2/tasks?archived=maybe").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, _) = app.get("/api/v2/topics?archived=maybe").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn lists_skip_notes_unless_asked() {
        let app = setup().await;
        seed(
            &app,
            &[(
                "task",
                "n",
                json!({"title": "Rust book", "topic_id": "launch", "status": null}),
            )],
        )
        .await;
        assert_eq!(ids(&app, "").await, ["a", "b", "c", "a1"]);
        assert_eq!(ids(&app, "?notes=only").await, ["n"]);
        assert_eq!(
            ids(&app, "?notes=include&topic=launch&sort=manual").await,
            ["n", "b", "a"]
        );
        let (_, n) = app.get("/api/v2/tasks/n").await;
        assert_eq!(n["status"], json!(null));
        let (_, a) = app.get("/api/v2/tasks/a").await;
        assert_eq!(a["status"], "todo");
        assert_eq!(
            ids(&app, "?status=in_progress,none&notes=include").await,
            ["b", "n"]
        );
        assert_eq!(ids(&app, "?status=none").await, ["n"]);
        assert_eq!(ids(&app, "?status=todo&notes=only").await, ["n"]);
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
        assert_eq!(ids(&app, "?space=w").await, ["a", "b", "a1"]);
        assert_eq!(ids(&app, "?status=in_progress,done").await, ["b", "a1"]);
        assert_eq!(ids(&app, "?label=bug").await, ["a"]);
        assert_eq!(ids(&app, "?topic=launch&sort=manual").await, ["b", "a"]);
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
        let (_, b) = app.get("/api/v2/tasks/b").await;
        assert_eq!(
            (b["estimate"].clone(), b["do_on"].clone()),
            (json!(90), json!("2026-12-09"))
        );
        let (_, a) = app.get("/api/v2/tasks/a").await;
        assert_eq!(
            (a["estimate"].clone(), a["do_on"].clone()),
            (json!(null), json!(null))
        );
        assert_eq!(a["do_at"], json!(null));
    }

    #[tokio::test]
    async fn a_task_can_be_planned_for_a_time_of_day() {
        let app = TestApp::new().await;
        app.post("/api/v2/spaces", json!({"id": "w", "name": "Work"}))
            .await;
        let (status, t) = app
            .post(
                "/api/v2/tasks",
                json!({"title": "Call the dentist", "estimate": 20, "do_on": "2026-12-21", "do_at": "10:00"}),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(t["do_at"], "10:00");
        app.post(
            "/api/v2/tasks",
            json!({"id": "late", "title": "Late one", "estimate": 20, "do_on": "2026-12-21", "do_at": "16:30"}),
        )
        .await;
        app.post(
            "/api/v2/tasks",
            json!({"id": "loose", "title": "Any time", "estimate": 20, "do_on": "2026-12-21"}),
        )
        .await;
        let (_, list) = app.get("/api/v2/tasks?sort=do_on").await;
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
                "/api/v2/tasks/00000001",
                Some(json!({"do_at": "10am"})),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(e["error"]["code"], "invalid_value");
        let (_, t) = app
            .request(
                Method::PATCH,
                "/api/v2/tasks/00000001",
                Some(json!({"do_at": null})),
            )
            .await;
        assert_eq!(t["do_at"], json!(null));

        // A time needs a day: refused alone, and gone with its day.
        let (status, e) = app
            .post(
                "/api/v2/tasks",
                json!({"title": "No day", "do_at": "09:00"}),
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
                "/api/v2/tasks/late",
                Some(json!({"do_on": null, "do_at": "09:00"})),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (_, t) = app
            .request(
                Method::PATCH,
                "/api/v2/tasks/late",
                Some(json!({"status": "done", "do_on": null})),
            )
            .await;
        assert_eq!((&t["do_on"], &t["do_at"]), (&json!(null), &json!(null)));
        let (status, _) = app
            .request(
                Method::PATCH,
                "/api/v2/tasks/late",
                Some(json!({"do_at": "09:00"})),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn a_task_can_take_several_days() {
        let app = TestApp::new().await;
        let new = json!({"id": "shed", "title": "Paint the shed", "estimate": 360,
                         "do_on": "2026-12-23", "do_until": "2026-12-25"});
        let (status, t) = app.post("/api/v2/tasks", new).await;
        assert_eq!(status, StatusCode::CREATED, "{t}");
        assert_eq!(t["do_until"], "2026-12-25");
        let patch = async |body: Value| {
            let uri = "/api/v2/tasks/shed";
            let (status, t) = app.request(Method::PATCH, uri, Some(body)).await;
            match status {
                StatusCode::OK => (t["do_on"].clone(), t["do_until"].clone()),
                _ => (json!(status.as_u16()), t["error"]["message"].clone()),
            }
        };
        let days = |on: &str, until: &str| (json!(on), json!(until));

        // It fits a range that any of its days is in.
        let found = async |q: &str| ids(&app, &format!("?{q}")).await.len();
        assert_eq!(found("do_on_after=2026-12-25").await, 1);
        assert_eq!(found("do_on_after=2026-12-26").await, 0);
        assert_eq!(
            found("do_on_before=2026-12-24&do_on_after=2026-12-24").await,
            1
        );
        assert_eq!(found("do_on_before=2026-12-22").await, 0);

        // Its first day alone moves them all. Both sent are taken as they are.
        assert_eq!(
            patch(json!({"do_on": "2026-12-30"})).await,
            days("2026-12-30", "2027-01-01")
        );
        assert_eq!(
            patch(json!({"do_on": "2026-12-28", "do_until": "2027-01-01"})).await,
            days("2026-12-28", "2027-01-01")
        );
        let (code, why) = patch(json!({"do_until": "2026-12-27"})).await;
        assert_eq!(code, 400);
        assert!(why.as_str().unwrap().contains("before do_on"), "{why}");
        assert_eq!(patch(json!({"do_until": "soon"})).await.0, 422);

        // The same day twice is a task of one day, and stays one when it moves.
        for body in [
            json!({"do_until": "2026-12-28"}),
            json!({"do_on": "2026-12-27"}),
        ] {
            assert_eq!(patch(body).await.1, Value::Null);
        }
        patch(json!({"do_until": "2026-12-29"})).await;
        let cleared = patch(json!({"do_on": null, "status": "done"})).await;
        assert_eq!(cleared, (Value::Null, Value::Null));
        let (code, why) = patch(json!({"do_until": "2026-12-29"})).await;
        assert_eq!(code, 400);
        assert!(why.as_str().unwrap().contains("send do_on"), "{why}");
    }

    #[tokio::test]
    async fn a_device_that_knows_no_last_day_is_never_refused() {
        let app = TestApp::new().await;
        let task = |more: Value| {
            let mut t = json!({"title": "Paint the shed", "estimate": 360, "do_on": "2026-12-23", "do_until": "2026-12-25"});
            t.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            t
        };
        // An older app moves the day past the last one, or takes it away.
        seed(
            &app,
            &[
                ("task", "past", task(json!({"do_on": "2026-12-28"}))),
                ("task", "none", task(json!({"do_on": null}))),
            ],
        )
        .await;
        for id in ["past", "none"] {
            let (_, t) = app.get(&format!("/api/v2/tasks/{id}")).await;
            assert_eq!(t["do_until"], Value::Null, "{id}");
            // Other edits still go through.
            let uri = format!("/api/v2/tasks/{id}");
            let body = json!({"title": "Paint it"});
            let (status, _) = app.request(Method::PATCH, &uri, Some(body)).await;
            assert_eq!(status, StatusCode::OK, "{id}");
        }
        assert_eq!(ids(&app, "?do_on_after=2026-12-28").await, ["past"]);
        assert!(ids(&app, "?do_on_after=2026-12-29").await.is_empty());
        // Planned again, the old last day doesn't come back.
        let body = json!({"do_on": "2026-12-21"});
        let (_, t) = app
            .request(Method::PATCH, "/api/v2/tasks/past", Some(body))
            .await;
        assert_eq!(t["do_until"], Value::Null);
    }

    #[tokio::test]
    async fn filters_by_space_through_the_topic() {
        let app = setup().await;
        seed(
            &app,
            &[
                ("space", "k", json!({"name": "Kernels"})),
                ("space", "j", json!({"name": "Japanese"})),
                ("topic", "launch", json!({"space_id": "k"})),
                ("task", "c", json!({"space_id": "j"})),
                ("task", "a1", json!({"space_id": null})),
            ],
        )
        .await;
        assert_eq!(ids(&app, "?space=k&sort=manual").await, ["b", "a"]);
        assert_eq!(ids(&app, "?space=j").await, ["c"]);
        assert_eq!(ids(&app, "?no_space=true").await, ["a1"]);
        assert_eq!(
            ids(&app, "?no_space=false&sort=manual").await,
            ["c", "b", "a"]
        );
    }

    #[tokio::test]
    async fn moving_out_of_a_topic_and_choosing_a_space_in_one_patch() {
        let app = setup().await;
        seed(
            &app,
            &[
                ("space", "k", json!({"name": "Kernels"})),
                ("space", "j", json!({"name": "Japanese"})),
                ("topic", "launch", json!({"space_id": "k"})),
            ],
        )
        .await;
        let (status, a) = app
            .request(
                axum::http::Method::PATCH,
                "/api/v2/tasks/a",
                Some(json!({"space_id": "j", "topic_id": null})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{a}");
        assert_eq!(
            (a["topic_id"].clone(), a["space_id"].clone()),
            (json!(null), json!("j"))
        );
        let (_, b) = app
            .request(
                axum::http::Method::PATCH,
                "/api/v2/tasks/b",
                Some(json!({"topic_id": null})),
            )
            .await;
        assert_eq!(b["space_id"], "k", "it keeps the topic's");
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
            "?notes=yes",
        ] {
            let (status, _) = app.get(&format!("/api/v2/tasks{q}")).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{q}");
        }
    }

    #[tokio::test]
    async fn create_edit_delete() {
        let app = setup().await;
        let (status, new) = app
            .post(
                "/api/v2/tasks",
                json!({"title": "Book dentist", "due": "2026-12-20"}),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{new}");
        assert_eq!(new["short_id"], "00000006");
        assert_eq!(new["old_id"], Value::Null);
        assert_eq!(new["status"], "backlog", "no estimate, so Backlog");
        assert_eq!(new["labels"], json!([]));

        let (status, edited) = app
            .request(
                axum::http::Method::PATCH,
                "/api/v2/tasks/00000006",
                Some(json!({"status": "done", "priority": 2})),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(edited["status"], "done");
        assert!(edited["completed_at"].is_i64());

        let (status, _) = app
            .request(axum::http::Method::DELETE, "/api/v2/tasks/00000006", None)
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, _) = app.get("/api/v2/tasks/00000006").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn write_rules_apply() {
        let app = setup().await;
        // A command from before still says parent_id, and gets a related task.
        let new = json!({"title": "Find the cookie", "parent_id": "a", "status": "done"});
        let (status, body) = app.post("/api/v2/tasks", new).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        assert_eq!(body["parent_id"], Value::Null);
        assert_eq!(body["topic_id"], "launch");
        let uri = format!("/api/v2/tasks/{}", body["id"].as_str().unwrap());
        let link = &app.get(&uri).await.1["links"][0];
        assert_eq!(
            (&link["role"], &link["task"]["id"]),
            (&json!("relates"), &json!("a"))
        );
        assert_eq!(
            ids(&app, "?parent=a").await.len(),
            1,
            "and it can list them"
        );

        let (status, body) = app
            .request(
                axum::http::Method::PATCH,
                "/api/v2/tasks/b",
                Some(json!({"title": "ok", "priority": 7})),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "invalid_value");
        let (_, b) = app.get("/api/v2/tasks/b").await;
        assert_eq!(
            b["title"], "Write launch post",
            "the whole patch rolled back"
        );

        let (status, body) = app
            .request(
                axum::http::Method::PATCH,
                "/api/v2/tasks/b",
                Some(json!({"old_id": "PER-9"})),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "read_only");
    }

    #[tokio::test]
    async fn every_id_a_task_had_finds_it() {
        let app = setup().await;
        app.engine
            .db
            .call(|c| {
                c.execute_batch(
                    "UPDATE tasks SET old_id = 'PER-20' WHERE id = 'a';
                     INSERT INTO old_ids (old_id, task_id) VALUES ('PER-20', 'a'), ('WRK-3', 'a');",
                )?;
                Ok(())
            })
            .await
            .unwrap();
        for given in ["00000001", "ooooOOO1", "OOOOOOOL", "PER-20", "wrk-3", "a"] {
            let (status, t) = app.get(&format!("/api/v2/tasks/{given}")).await;
            assert_eq!(status, StatusCode::OK, "{given}");
            assert_eq!(t["id"], "a", "{given}");
            assert_eq!(t["short_id"], "00000001");
            assert_eq!(t["old_id"], "PER-20");
        }
        // Moving it changes none of them.
        let (_, moved) = app
            .request(
                axum::http::Method::PATCH,
                "/api/v2/tasks/PER-20",
                Some(json!({"spaces": ["p"]})),
            )
            .await;
        assert_eq!(moved["short_id"], "00000001");
    }

    #[tokio::test]
    async fn a_task_can_come_with_its_short_id() {
        let app = setup().await;
        let (status, t) = app
            .post(
                "/api/v2/tasks",
                json!({"title": "Call mom", "short_id": "7k3m9x2q"}),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{t}");
        assert_eq!(t["short_id"], "7k3m9x2q");
        let (_, twin) = app
            .post(
                "/api/v2/tasks",
                json!({"title": "Call dad", "short_id": "7k3m9x2q"}),
            )
            .await;
        assert_ne!(twin["short_id"], "7k3m9x2q", "one task to an id");
        assert_eq!(twin["title"], "Call dad");
    }

    #[tokio::test]
    async fn get_by_id_or_short_id() {
        let app = setup().await;
        let (_, a) = app.get("/api/v2/tasks/a").await;
        assert_eq!(a["short_id"], "00000001");
        assert_eq!(a["labels"], json!(["bug"]));

        let (status, by_key) = app.get("/api/v2/tasks/00000001").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(by_key["id"], "a");
        let (_, per) = app.get("/api/v2/tasks/00000003").await;
        assert_eq!(per["id"], "c");
        let (status, _) = app.get("/api/v2/tasks/PER-9").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _) = app.get("/api/v2/tasks/gone").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn a_task_or_note_can_be_in_several_spaces() {
        let app = TestApp::new().await;
        app.post("/api/v2/spaces", json!({"id": "p", "name": "Personal"}))
            .await;
        for a in ["a", "b", "c"] {
            app.space(a).await;
        }
        app.post(
            "/api/v2/topics",
            json!({"id": "t", "name": "T", "spaces": ["a", "b"]}),
        )
        .await;
        let (status, i) = app
            .post(
                "/api/v2/tasks",
                json!({"id": "i", "title": "Dig", "spaces": ["b", "c"]}),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{i}");
        assert_eq!(
            (&i["spaces"], &i["space_id"]),
            (&json!(["b", "c"]), &json!("b"))
        );

        let patch = async |body: Value| {
            let (status, i) = app
                .request(Method::PATCH, "/api/v2/tasks/i", Some(body))
                .await;
            assert_eq!(status, StatusCode::OK, "{i}");
            i
        };
        // In a topic it's in the topic's spaces, and keeps the ones added by hand.
        let i = patch(json!({"topic_id": "t"})).await;
        assert_eq!(i["spaces"], json!(["a", "b", "c"]));
        // The topic's stay whatever is said; only its own change.
        let i = patch(json!({"spaces": ["a"]})).await;
        assert_eq!(i["spaces"], json!(["a", "b"]));
        let i = patch(json!({"spaces": ["c", "a"]})).await;
        assert_eq!(i["spaces"], json!(["a", "b", "c"]));
        // Out of the topic, it keeps the topic's main space and its own.
        let i = patch(json!({"topic_id": null})).await;
        assert_eq!(i["spaces"], json!(["a", "c"]));
        let i = patch(json!({"spaces": []})).await;
        assert_eq!(i["spaces"], json!([]), "a task can be in none");
        assert_eq!(ids(&app, "?no_space=true").await, ["i"]);

        // So can a note.
        let i = patch(json!({"spaces": ["a", "b"], "status": null})).await;
        assert_eq!(i["spaces"], json!(["a", "b"]));
        let i = patch(json!({"spaces": []})).await;
        assert_eq!((&i["status"], &i["spaces"]), (&json!(null), &json!([])));
    }
}
