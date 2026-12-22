//! Spaces: their keys.

use rusqlite::{OptionalExtension, Transaction};
use serde_json::Value;

use super::Checked;
use crate::model::Reject;

/// Checks a change to `field` of the space `id`.
pub fn check(tx: &Transaction<'_>, id: &str, field: &str, value: &Value) -> Checked {
    // Agents are scoped by space key, so two live spaces with one key
    // would let an agent for one see the other.
    if matches!(field, "key" | "deleted") {
        let key: Option<String> = match field {
            "key" => value.as_str().map(str::to_owned),
            _ if value == &Value::Bool(false) => tx
                .query_row("SELECT key FROM spaces WHERE id = ?1", [id], |r| r.get(0))
                .optional()?
                .flatten(),
            _ => None,
        };
        if let Some(key) = key {
            let taken: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM spaces
                 WHERE upper(key) = upper(?1) AND id <> ?2 AND deleted = 0)",
                [key.as_str(), id],
                |r| r.get(0),
            )?;
            if taken {
                return Ok(Err(Reject::new(
                    "key_taken",
                    format!("another space already uses the key {key:?}"),
                )));
            }
        }
    }

    // A space's key is the start of its tasks' ids (GAR-12), so it stays
    // put once the space has tasks. Remove this check to let keys change;
    // old ids would then stop finding their tasks.
    if field == "key" {
        if let Some(key) = value.as_str() {
            let locked: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM spaces s JOIN tasks t ON t.space_id = s.id
                 WHERE s.id = ?1 AND s.key IS NOT ?2 AND t.deleted = 0)",
                [id, key],
                |r| r.get(0),
            )?;
            if locked {
                return Ok(Err(Reject::new(
                    "key_locked",
                    "the space has tasks whose ids use its key, so the key can't change",
                )));
            }
        }
    }
    Ok(Ok(()))
}
