//! The JSON API for the CLI, scripts and quick edits.
//!
//! Writes go through the change engine like any device's, so synced
//! clients see them. Ids may be given by the caller (so a local-first CLI
//! can make one offline); otherwise the server makes a UUIDv7.

pub mod checklist;
pub mod habits;
pub mod issues;
pub mod labels;
pub mod projects;
pub mod spaces;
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
        .merge(issues::routes())
        .merge(habits::routes())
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

/// Sets the fields in `body` on an existing row, all or nothing.
pub async fn update(
    engine: &Engine,
    author: Author,
    entity: Entity,
    id: String,
    body: Fields,
) -> ApiResult<()> {
    let found = engine
        .write(author, move |w| {
            if !exists(w.tx(), entity, &id)? {
                return Ok(false);
            }
            for (field, value) in body {
                w.set(entity, &id, &field, value)?;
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

/// Soft-deletes a row, so the delete syncs.
pub async fn remove(engine: &Engine, author: Author, entity: Entity, id: String) -> ApiResult<()> {
    let mut body = Fields::new();
    body.insert("deleted".into(), Value::Bool(true));
    update(engine, author, entity, id, body).await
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
