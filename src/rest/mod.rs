//! The JSON API for the CLI, scripts and quick edits.
//!
//! Writes go through the change engine like any device's, so synced
//! clients see them. Ids may be given by the caller (so a local-first CLI
//! can make one offline); otherwise the server makes a UUIDv7.

pub mod checklist;
pub mod habits;
pub mod interests;
pub mod labels;
pub mod projects;
pub mod spaces;
pub mod tasks;
pub mod time;

use axum::Router;
use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::engine::{Author, Engine};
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
        .merge(checklist::routes())
        .merge(time::routes())
        .route("/api/me", axum::routing::get(crate::auth::me))
}

/// Creates a row. `defaults` fill fields the body leaves out; `required`
/// must be in the body. Returns the new id.
pub async fn create(
    engine: &Engine,
    author: Author,
    entity: Entity,
    mut body: Fields,
    defaults: &[(&str, Value)],
    required: &[&str],
) -> ApiResult<String> {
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

    let new_id = id.clone();
    let created = engine
        .write(author, move |w| {
            if exists(w.tx(), entity, &new_id)? {
                return Ok(false);
            }
            for (field, value) in fields {
                w.set(entity, &new_id, &field, value)?;
            }
            Ok(true)
        })
        .await?;
    if !created {
        return Err(ApiError::Conflict(format!(
            "a {} with id {id:?} already exists",
            entity.as_str()
        )));
    }
    Ok(id)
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
    let undelete = body.get("deleted") == Some(&Value::Bool(false));
    let state = if undelete { Row::Any } else { Row::Live };
    write(engine, author, entity, id, body, state).await
}

/// Soft-deletes a row, so the delete syncs. Deleting a deleted row is
/// still fine.
pub async fn remove(engine: &Engine, author: Author, entity: Entity, id: String) -> ApiResult<()> {
    let mut body = Fields::new();
    body.insert("deleted".into(), Value::Bool(true));
    write(engine, author, entity, id, body, Row::Any).await
}

/// Which rows a write may land on.
#[derive(Clone, Copy)]
enum Row {
    Live,
    Any,
}

async fn write(
    engine: &Engine,
    author: Author,
    entity: Entity,
    id: String,
    body: Fields,
    state: Row,
) -> ApiResult<()> {
    let found = engine
        .write(author, move |w| {
            let found = match state {
                Row::Live => live(w.tx(), entity, &id)?,
                Row::Any => exists(w.tx(), entity, &id)?,
            };
            if !found {
                return Ok(false);
            }
            // A task's timer follows its status (see timer::follow_status).
            let status_change = match (entity, body.get("status")) {
                (Entity::Task, Some(Value::String(to))) => {
                    let was: String =
                        w.tx()
                            .query_row("SELECT status FROM tasks WHERE id = ?1", [&id], |r| {
                                r.get(0)
                            })?;
                    Some((was, to.clone()))
                }
                _ => None,
            };
            for (field, value) in body {
                w.set(entity, &id, &field, value)?;
            }
            if let Some((was, to)) = status_change {
                crate::timer::follow_status(w, &id, &was, &to, crate::timer::now_ms())?;
            }
            Ok(true)
        })
        .await?;
    if found {
        Ok(())
    } else {
        Err(not_found(entity))
    }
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
            (
                "/api/projects",
                json!({"id": "pr", "space_id": "p", "name": "Car"}),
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
