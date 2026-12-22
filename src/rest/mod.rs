//! The JSON API for the CLI, scripts and quick edits.
//!
//! Writes go through the change engine like any device's, so synced
//! clients see them. Ids may be given by the caller (so a local-first CLI
//! can make one offline); otherwise the server makes a UUIDv7.

pub mod agent;
pub mod checklist;
pub mod habits;
pub mod interests;
pub mod labels;
pub mod links;
pub mod projects;
pub mod review;
pub mod search;
pub mod settings;
pub mod spaces;
pub mod tasks;
pub mod time;

use axum::Router;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Map, Value};

use crate::areas;
use crate::engine::{Author, Engine, LocalWriter};
use crate::error::{ApiError, ApiResult};
use crate::model::{self, Entity};

pub type Fields = Map<String, Value>;

pub fn routes() -> Router<Engine> {
    Router::new()
        .merge(spaces::routes())
        .merge(labels::routes())
        .merge(projects::routes())
        .merge(tasks::routes())
        .merge(habits::routes())
        .merge(interests::routes())
        .merge(settings::routes())
        .merge(search::routes())
        .merge(review::routes())
        .merge(checklist::routes())
        .merge(links::routes())
        .merge(time::routes())
        .merge(agent::routes())
        .route("/api/me", axum::routing::get(crate::auth::me))
}

/// Creates a row. `defaults` fill fields the body leaves out; `required`
/// must be in the body. Returns the new id.
pub async fn create(
    engine: &Engine,
    author: Author,
    entity: Entity,
    body: Fields,
    defaults: &[(&str, Value)],
    required: &[&str],
) -> ApiResult<String> {
    let (id, fields) = prepare(body, defaults, required)?;
    let new_id = id.clone();
    engine
        .write(author, move |w| insert_in(w, entity, &new_id, fields))
        .await?;
    Ok(id)
}

/// Checks a new row's body and fills in its id and defaults, without
/// touching the database: the id (the caller's or a new UUIDv7) and every
/// field to set.
pub fn prepare(
    mut body: Fields,
    defaults: &[(&str, Value)],
    required: &[&str],
) -> ApiResult<(String, Vec<(String, Value)>)> {
    let id = match body.remove("id") {
        None => uuid::Uuid::now_v7().to_string(),
        Some(Value::String(id)) if model::valid_id(&id) => id,
        Some(_) => {
            return Err(ApiError::BadRequest(
                "id must be 1-64 letters, digits, _ or -".into(),
            ));
        }
    };
    if let Some(missing) = required.iter().find(|f| !body.contains_key(**f)) {
        return Err(ApiError::BadRequest(format!("{missing} is required")));
    }
    let mut fields: Vec<(String, Value)> = defaults
        .iter()
        .filter(|(f, _)| !body.contains_key(*f))
        .map(|(f, v)| (f.to_string(), v.clone()))
        .collect();
    fields.extend(body);
    Ok((id, fields))
}

/// Inserts a row made by [`prepare`] inside an open write. A row with that
/// id already there is a conflict.
pub fn insert_in(
    w: &mut LocalWriter<'_>,
    entity: Entity,
    id: &str,
    fields: Vec<(String, Value)>,
) -> anyhow::Result<()> {
    if exists(w.tx(), entity, id)? {
        return Err(ApiError::Conflict(format!(
            "a {} with id {id:?} already exists",
            entity.as_str()
        ))
        .into());
    }
    let mut fields = fields;
    let areas = match fields.iter().position(|(f, _)| f == "areas") {
        Some(at) if holds_areas(entity) => {
            let given = areas::parse(&fields.remove(at).1)?;
            one_of(
                fields
                    .iter()
                    .any(|(f, v)| f == "interest_id" && !v.is_null()),
            )?;
            fields.retain(|(f, _)| f != "interest_id");
            Some(given)
        }
        _ => None,
    };
    if entity == Entity::Task {
        let note = fields
            .iter()
            .any(|(f, v)| f == "kind" && v.as_str() == Some("note"));
        for (f, v) in &mut fields {
            if note && f == "status" && matches!(v.as_str(), Some("backlog" | "in_progress")) {
                *v = Value::from("todo");
            }
        }
    }
    // A subtask with no project of its own goes in its parent's.
    let space = fields
        .iter()
        .find_map(|(f, v)| (f == "space_id").then(|| v.as_str()))
        .flatten()
        .map(str::to_owned);
    let space = space.as_deref();
    let parent = fields
        .iter()
        .find_map(|(f, v)| (f == "parent_id").then(|| v.as_str().map(str::to_owned)))
        .flatten();
    if entity == Entity::Task
        && let Some(parent) = parent
        && !fields
            .iter()
            .any(|(f, v)| f == "project_id" && !v.is_null())
        && let Some(project) = parent_project(w.tx(), &parent, space)?
    {
        fields.retain(|(f, _)| f != "project_id");
        fields.push(("project_id".into(), Value::from(project)));
    }
    end_position(w.tx(), entity, &mut fields)?;
    // A task's project goes first, as in [`update_in`].
    let (first, rest): (Vec<_>, Vec<_>) = fields.into_iter().partition(|(f, _)| f == "project_id");
    for (field, value) in first.into_iter().chain(rest) {
        w.set(entity, id, &field, value)?;
    }
    if let Some(areas) = areas {
        areas::set_in(w, entity, id, &areas)?;
    }
    if entity == Entity::Project {
        areas::needs_area(w.tx(), id)?;
    }
    if entity == Entity::Task {
        needs_estimate(w.tx(), id)?;
        needs_home(w.tx(), id)?;
        needs_day(w.tx(), id)?;
    }
    Ok(())
}

/// A new space, interest, or project or habit in its space, with no
/// position given (or ""), goes at the end of its list, as the web app puts
/// it. Tasks keep "" as the web app leaves them.
fn end_position(
    c: &Connection,
    entity: Entity,
    fields: &mut [(String, Value)],
) -> rusqlite::Result<()> {
    let scoped = match entity {
        Entity::Space | Entity::Interest => false,
        Entity::Project | Entity::Habit => true,
        _ => return Ok(()),
    };
    let Some(at) = fields
        .iter()
        .position(|(f, v)| f == "position" && v.as_str() == Some(""))
    else {
        return Ok(());
    };
    let space = fields
        .iter()
        .find_map(|(f, v)| (f == "space_id").then(|| v.as_str().map(str::to_owned)))
        .flatten();
    let table = entity.table();
    let last: Option<String> = if scoped {
        c.query_row(
            &format!("SELECT max(position) FROM {table} WHERE deleted = 0 AND space_id IS ?1"),
            [&space],
            |r| r.get(0),
        )?
    } else {
        c.query_row(
            &format!("SELECT max(position) FROM {table} WHERE deleted = 0"),
            [],
            |r| r.get(0),
        )?
    };
    let last = last.unwrap_or_default();
    fields[at].1 = Value::from(crate::order::after(&last).unwrap_or_else(|| format!("{last}i")));
    Ok(())
}

/// Sets the fields in `body` on a live row, all or nothing. A deleted row
/// answers 404 and nothing is saved, unless the body brings it back with
/// `"deleted": false`.
pub async fn update(
    engine: &Engine,
    author: Author,
    entity: Entity,
    id: String,
    body: Fields,
) -> ApiResult<()> {
    engine
        .write(author, move |w| update_in(w, entity, &id, body))
        .await?;
    Ok(())
}

/// [`update`] inside an open write.
pub fn update_in(
    w: &mut LocalWriter<'_>,
    entity: Entity,
    id: &str,
    body: Fields,
) -> anyhow::Result<()> {
    let undelete = body.get("deleted") == Some(&Value::Bool(false));
    let state = if undelete { Row::Any } else { Row::Live };
    let mut body = body;
    let kids = if entity == Entity::Task {
        moving_space(w.tx(), id, &mut body)?
    } else {
        Vec::new()
    };
    set_in(w, entity, id, body.clone(), state)?;
    // Subtasks go along, with the same rules.
    if let Some(space) = body.get("space_id") {
        for kid in kids {
            let mut f = Fields::new();
            f.insert("space_id".into(), space.clone());
            update_in(w, Entity::Task, &kid, f)?;
        }
    }
    Ok(())
}

/// When a change moves a task to another space, its project and labels
/// from the old space come off, as the web app does: they don't belong in
/// the new one. Returns the subtasks to move with it: those in the old
/// space. A subtask already in some other space stays where it is, so a
/// move never reaches into a space the caller may not see.
fn moving_space(c: &Connection, id: &str, body: &mut Fields) -> anyhow::Result<Vec<String>> {
    let Some(Value::String(to)) = body.get("space_id").cloned() else {
        return Ok(Vec::new());
    };
    let Some((from, project, labels)) = c
        .query_row(
            "SELECT space_id, project_id, labels FROM tasks WHERE id = ?1",
            [id],
            |r| {
                Ok((
                    r.get::<_, Option<String>>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, String>(2)?,
                ))
            },
        )
        .optional()?
    else {
        return Ok(Vec::new());
    };
    if from.as_deref() == Some(to.as_str()) {
        return Ok(Vec::new());
    }
    let in_space = |table: &str, row: &str| -> rusqlite::Result<bool> {
        c.query_row(
            &format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE id = ?1 AND (space_id IS NULL OR space_id = ?2))"),
            [row, to.as_str()],
            |r| r.get(0),
        )
    };
    if !body.contains_key("project_id") {
        if let Some(p) = project {
            if !in_space("projects", &p)? {
                body.insert("project_id".into(), Value::Null);
            }
        }
    }
    let given = body.get("labels").cloned();
    let list = match given {
        Some(Value::Array(l)) => l,
        Some(_) => return Ok(kids(c, id, from.as_deref())?),
        None => serde_json::from_str::<Vec<Value>>(&labels).unwrap_or_default(),
    };
    let mut keep = Vec::new();
    for l in &list {
        if let Some(l) = l.as_str() {
            if in_space("labels", l)? {
                keep.push(Value::String(l.to_owned()));
            }
        }
    }
    if keep.len() != list.len() || body.contains_key("labels") {
        body.insert("labels".into(), Value::Array(keep));
    }
    Ok(kids(c, id, from.as_deref())?)
}

fn kids(c: &Connection, id: &str, space: Option<&str>) -> rusqlite::Result<Vec<String>> {
    c.prepare("SELECT id FROM tasks WHERE parent_id = ?1 AND deleted = 0 AND space_id IS ?2")?
        .query_map(rusqlite::params![id, space], |r| r.get(0))?
        .collect()
}

/// Soft-deletes a row, so the delete syncs. Deleting a deleted row is
/// still fine.
pub async fn remove(engine: &Engine, author: Author, entity: Entity, id: String) -> ApiResult<()> {
    let mut body = Fields::new();
    body.insert("deleted".into(), Value::Bool(true));
    engine
        .write(author, move |w| set_in(w, entity, &id, body, Row::Any))
        .await?;
    Ok(())
}

/// Which rows a write may land on.
#[derive(Clone, Copy)]
enum Row {
    Live,
    Any,
}

fn set_in(
    w: &mut LocalWriter<'_>,
    entity: Entity,
    id: &str,
    body: Fields,
    state: Row,
) -> anyhow::Result<()> {
    let found = match state {
        Row::Live => live(w.tx(), entity, id)?,
        Row::Any => exists(w.tx(), entity, id)?,
    };
    if !found {
        return Err(not_found(entity).into());
    }
    let mut body = body;
    let areas = match body.remove("areas") {
        Some(given) if holds_areas(entity) => {
            one_of(body.contains_key("interest_id"))?;
            Some(areas::parse(&given)?)
        }
        Some(given) => {
            body.insert("areas".into(), given);
            None
        }
        None => None,
    };
    let closed = match entity {
        Entity::Project => crate::closing::topic_fields(w.tx(), id, &mut body)?,
        _ => None,
    };
    let topic_area =
        entity == Entity::Project && (areas.is_some() || body.contains_key("interest_id"));
    if entity == Entity::Task {
        note_status(w.tx(), id, &mut body)?;
    }
    // A task moved under a parent goes in its parent's project, if it has
    // one here, unless the write says which project.
    if entity == Entity::Task
        && !body.contains_key("project_id")
        && let Some(Value::String(parent)) = body.get("parent_id")
    {
        let (current, space): (Option<String>, Option<String>) = w.tx().query_row(
            "SELECT project_id, space_id FROM tasks WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let space = match body.get("space_id") {
            Some(s) => s.as_str().map(str::to_owned),
            None => space,
        };
        let project = parent_project(w.tx(), parent, space.as_deref())?;
        if project.is_some() && project != current {
            body.insert("project_id".into(), Value::from(project));
        }
    }
    // A task's timer follows its status (see timer::follow_status).
    let status_change = match (entity, body.get("status")) {
        (Entity::Task, Some(Value::String(to))) => {
            let was: String =
                w.tx()
                    .query_row("SELECT status FROM tasks WHERE id = ?1", [id], |r| r.get(0))?;
            Some((was, to.clone()))
        }
        _ => None,
    };
    let gate =
        entity == Entity::Task && (body.contains_key("status") || body.contains_key("estimate"));
    let home = entity == Entity::Task
        && (areas.is_some()
            || ["kind", "project_id", "interest_id"]
                .iter()
                .any(|f| body.contains_key(*f)));
    // Clearing a task's day clears its time too: a time is on a day.
    if entity == Entity::Task
        && body.get("do_on") == Some(&Value::Null)
        && !body.contains_key("do_at")
    {
        body.insert("do_at".into(), Value::Null);
    }
    let planned = entity == Entity::Task && body.contains_key("do_at");
    // A task's project goes first, so the interest that comes with it can
    // be changed by the same write (see engine::follow_project).
    if let Some(project) = body.remove("project_id") {
        w.set(entity, id, "project_id", project)?;
    }
    for (field, value) in body {
        w.set(entity, id, &field, value)?;
    }
    if let Some(areas) = areas {
        areas::set_in(w, entity, id, &areas)?;
    }
    if topic_area {
        areas::needs_area(w.tx(), id)?;
    }
    if gate {
        needs_estimate(w.tx(), id)?;
    }
    if home {
        needs_home(w.tx(), id)?;
    }
    if planned {
        needs_day(w.tx(), id)?;
    }
    if let Some((was, to)) = status_change {
        crate::timer::follow_status(w, id, &was, &to, crate::timer::now_ms())?;
    }
    if closed == Some(false) {
        crate::closing::open_topic_area_in(w, id)?;
    }
    Ok(())
}

/// A column holding JSON text, as JSON.
fn json_text(r: &rusqlite::Row<'_>, column: &str) -> rusqlite::Result<Value> {
    let text: String = r.get(column)?;
    Ok(serde_json::from_str(&text).unwrap_or(Value::Null))
}

/// Topics, tasks and notes can be in several areas, sent as `areas`.
fn holds_areas(entity: Entity) -> bool {
    matches!(entity, Entity::Project | Entity::Task)
}

/// `areas` says every area, the main one included, so `interest_id` beside
/// it could only disagree.
fn one_of(both: bool) -> ApiResult<()> {
    match both {
        true => Err(ApiError::BadRequest(
            "send areas or interest_id, not both: areas has the main one first".into(),
        )),
        false => Ok(()),
    }
}

/// A note has no Backlog or In progress, as in the web app: a write that
/// makes a task a note moves it to Todo from either.
fn note_status(c: &Connection, id: &str, body: &mut Fields) -> anyhow::Result<()> {
    if body.get("kind").and_then(Value::as_str) != Some("note") {
        return Ok(());
    }
    let status = match body.get("status") {
        Some(s) => s.as_str().map(str::to_owned),
        None => c
            .query_row("SELECT status FROM tasks WHERE id = ?1", [id], |r| r.get(0))
            .optional()?,
    };
    if matches!(status.as_deref(), Some("backlog" | "in_progress")) {
        body.insert("status".into(), Value::from("todo"));
    }
    Ok(())
}

/// The live project of the task `parent`, if it has one in `space`: a
/// project in another space is no home for a task here.
fn parent_project(
    c: &Connection,
    parent: &str,
    space: Option<&str>,
) -> rusqlite::Result<Option<String>> {
    c.query_row(
        "SELECT p.id FROM tasks t JOIN projects p ON p.id = t.project_id AND p.deleted = 0
         WHERE t.id = ?1 AND p.space_id IS ?2",
        rusqlite::params![parent, space],
        |r| r.get(0),
    )
    .optional()
}

/// The status a new task starts in when the caller doesn't say: Todo with
/// an estimate, Backlog without one, so a quick add is never turned away.
/// A note starts in Todo: it is open until ticked, and takes no estimate.
pub fn default_task_status(body: &Fields) -> Value {
    if body.get("kind").and_then(Value::as_str) == Some("note") {
        return Value::from("todo");
    }
    match body.get("estimate") {
        Some(v) if !v.is_null() => Value::from("todo"),
        _ => Value::from("backlog"),
    }
}

/// Todo and In progress need an estimate. Only the API checks this, not
/// sync, so a device that was offline is never turned away; such a task
/// shows as unestimated instead. A note is no work, so it never needs one.
fn needs_estimate(c: &Connection, id: &str) -> anyhow::Result<()> {
    let (status, estimate, key, kind): (String, Option<i64>, Option<String>, String) = c
        .query_row(
            "SELECT t.status, t.estimate, s.key || '-' || t.number, t.kind
         FROM tasks t LEFT JOIN spaces s ON s.id = t.space_id WHERE t.id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
    if kind == "task" && estimate.is_none() && matches!(status.as_str(), "todo" | "in_progress") {
        let what = if status == "todo" {
            "Todo"
        } else {
            "In progress"
        };
        return Err(ApiError::BadRequest(format!(
            "{} needs an estimate to be in {what}: send estimate (like 45m or 1h30), \
             or keep it in backlog",
            key.unwrap_or_else(|| "the task".into())
        ))
        .into());
    }
    Ok(())
}

/// A time to work on a task is a time on its day (`do_on`), so a task with
/// a time needs a day.
fn needs_day(c: &Connection, id: &str) -> anyhow::Result<()> {
    let timeless: bool = c.query_row(
        "SELECT do_at IS NOT NULL AND do_on IS NULL FROM tasks WHERE id = ?1",
        [id],
        |r| r.get(0),
    )?;
    if timeless {
        return Err(ApiError::BadRequest(
            "do_at is a time on the task's day: send do_on (YYYY-MM-DD) with it, \
             or give the task a day first"
                .into(),
        )
        .into());
    }
    Ok(())
}

/// A note lives on its project's or its interest's page, so it needs one of
/// them; the Inbox holds tasks only.
fn needs_home(c: &Connection, id: &str) -> anyhow::Result<()> {
    let homeless: bool = c.query_row(
        &format!(
            "SELECT kind = 'note' AND {} FROM tasks WHERE id = ?1",
            crate::areas::task_loose("tasks")
        ),
        [id],
        |r| r.get(0),
    )?;
    if homeless {
        return Err(ApiError::BadRequest(
            "a note needs a topic or an area to live on: send one, \
             or keep it a task"
                .into(),
        )
        .into());
    }
    Ok(())
}

pub fn not_found(entity: Entity) -> ApiError {
    ApiError::NotFound(format!("no such {}", entity.as_str()))
}

fn exists(conn: &Connection, entity: Entity, id: &str) -> rusqlite::Result<bool> {
    conn.query_row(
        &format!(
            "SELECT EXISTS (SELECT 1 FROM {} WHERE id = ?1)",
            entity.table()
        ),
        [id],
        |r| r.get(0),
    )
}

fn live(conn: &Connection, entity: Entity, id: &str) -> rusqlite::Result<bool> {
    conn.query_row(
        &format!(
            "SELECT EXISTS (SELECT 1 FROM {} WHERE id = ?1 AND deleted = 0)",
            entity.table()
        ),
        [id],
        |r| r.get(0),
    )
}

#[cfg(test)]
mod tests {
    use crate::testutil::TestApp;
    use axum::http::{Method, StatusCode};
    use serde_json::{Value, json};

    async fn column(app: &TestApp, table: &str, field: &str, id: &str) -> Value {
        let sql = format!("SELECT {field} FROM {table} WHERE id = ?1");
        let id = id.to_owned();
        app.engine
            .db
            .call(move |c| {
                Ok(c.query_row(&sql, [id], |r| {
                    Ok(match r.get_ref(0)? {
                        rusqlite::types::ValueRef::Text(t) => {
                            json!(String::from_utf8_lossy(t))
                        }
                        rusqlite::types::ValueRef::Integer(n) => json!(n),
                        _ => Value::Null,
                    })
                })?)
            })
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn patch_on_deleted_row_saves_nothing() {
        let app = TestApp::new().await;
        let made = [
            (
                "/api/spaces",
                json!({"id": "p", "name": "Personal", "key": "PER"}),
            ),
            (
                "/api/spaces",
                json!({"id": "s", "name": "Side", "key": "SID"}),
            ),
            ("/api/labels", json!({"id": "l", "name": "bug"})),
            ("/api/interests", json!({"id": "n", "name": "Errands"})),
            (
                "/api/projects",
                json!({"id": "pr", "space_id": "p", "name": "Car", "areas": ["n"]}),
            ),
            (
                "/api/tasks",
                json!({"id": "i", "space_id": "p", "title": "Renew"}),
            ),
            (
                "/api/habits",
                json!({"id": "h", "space_id": "p", "name": "Piano"}),
            ),
            ("/api/tasks/i/checklist", json!({"id": "k", "text": "Form"})),
        ];
        for (at, body) in made {
            let (status, body) = app.post(at, body).await;
            assert_eq!(status, StatusCode::CREATED, "{at}: {body}");
        }
        // (row, table, id, field, can be brought back by PATCH). Tasks are
        // looked up among live ones first, so a deleted one stays gone.
        let rows = [
            ("/api/spaces/s", "spaces", "s", "name", true),
            ("/api/labels/l", "labels", "l", "name", true),
            ("/api/projects/pr", "projects", "pr", "name", true),
            ("/api/habits/h", "habits", "h", "name", true),
            ("/api/checklist/k", "checkitems", "k", "text", true),
            ("/api/tasks/i", "tasks", "i", "title", false),
        ];
        for (row, table, id, field, undelete) in rows {
            let before = column(&app, table, field, id).await;
            let (status, _) = app.request(Method::DELETE, row, None).await;
            assert_eq!(status, StatusCode::NO_CONTENT, "{row}");

            let (status, _) = app
                .request(Method::PATCH, row, Some(json!({ field: "Changed" })))
                .await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{row}");
            assert_eq!(column(&app, table, field, id).await, before, "{row} kept");
            assert_eq!(column(&app, table, "deleted", id).await, 1, "{row}");
            if !undelete {
                continue;
            }

            let back = json!({ "deleted": false, field: "Back" });
            let (status, body) = app.request(Method::PATCH, row, Some(back)).await;
            assert_eq!(status, StatusCode::OK, "{row} undelete: {body}");
            assert_eq!(column(&app, table, field, id).await, "Back", "{row}");
            assert_eq!(column(&app, table, "deleted", id).await, 0, "{row}");
        }
    }
}
