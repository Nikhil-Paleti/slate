//! Rules for a change that go past its value's kind (src/model.rs) and the
//! rows it points at, one file per entity. `engine::apply` runs them on
//! every write: devices, the API and agents alike.

use rusqlite::Transaction;
use serde_json::Value;

use crate::engine::checkin_id_fits;
use crate::model::{self, Entity, Reject};

mod area_item;
mod canvas;
mod link;
mod space;
mod task;

/// Ok(Err) turns the change away; Err is a database error.
pub type Checked = anyhow::Result<Result<(), Reject>>;

/// Rules on a row's own id, checked before anything it points at.
pub fn id(entity: Entity, id: &str, field: &str, value: &Value) -> Result<(), Reject> {
    if entity == Entity::Setting && id != model::SETTINGS_ID {
        return Err(Reject::new(
            "settings_id",
            format!("settings live in one row, id {:?}", model::SETTINGS_ID),
        ));
    }
    if entity == Entity::Checkin {
        if let Some(v) = value.as_str() {
            if !checkin_id_fits(id, field, v) {
                return Err(Reject::new(
                    "checkin_id",
                    "a check-in's id is <habit id>_<yyyymmdd>, matching its habit_id and date",
                ));
            }
        }
    }
    Ok(())
}

/// The entity's own rules, once the rows a change points at exist.
pub fn check(
    tx: &Transaction<'_>,
    entity: Entity,
    id: &str,
    field: &str,
    value: &Value,
) -> Checked {
    match entity {
        Entity::Canvas => canvas::check(id, field, value),
        Entity::Link => link::check(tx, id, field, value),
        Entity::Task => task::check(tx, id, field, value),
        Entity::Space => space::check(tx, id, field, value),
        Entity::TimeEntry => task::time_entry(tx, field, value),
        Entity::AreaItem => area_item::check(tx, id, field, value),
        _ => Ok(Ok(())),
    }
}

/// Whether a row with `id` is in `table`, deleted or not.
pub(crate) fn exists(tx: &Transaction<'_>, table: &str, id: &str) -> rusqlite::Result<bool> {
    tx.query_row(
        &format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE id = ?1)"),
        [id],
        |r| r.get(0),
    )
}

/// The answer to a change that points at a row the server hasn't got.
pub(crate) fn missing(what: &str, id: &str) -> Result<(), Reject> {
    Err(Reject::new(
        "missing_reference",
        format!("no {what} with id {id:?}; push it first"),
    ))
}
