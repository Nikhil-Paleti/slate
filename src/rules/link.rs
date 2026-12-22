//! Links: two different tasks, set once.

use rusqlite::{OptionalExtension, Transaction};
use serde_json::Value;

use super::Checked;
use crate::model::Reject;

/// Checks a change to `field` of the link `id`.
pub fn check(tx: &Transaction<'_>, id: &str, field: &str, value: &Value) -> Checked {
    // A link joins two different tasks.
    if matches!(field, "from_id" | "to_id") {
        let other = if field == "from_id" {
            "to_id"
        } else {
            "from_id"
        };
        let other_end: Option<String> = tx
            .query_row(
                &format!("SELECT {other} FROM links WHERE id = ?1"),
                [id],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        if other_end
            .as_deref()
            .is_some_and(|o| Some(o) == value.as_str())
        {
            return Ok(Err(Reject::new(
                "self_link",
                "a link joins two different tasks",
            )));
        }
        // Its id comes from its two tasks, so they're set once: two devices
        // that make the same link write the same ends, and a link to other
        // tasks is another link.
        let this_end: Option<String> = tx
            .query_row(
                &format!("SELECT {field} FROM links WHERE id = ?1"),
                [id],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        if this_end.is_some_and(|e| Some(e.as_str()) != value.as_str()) {
            return Ok(Err(Reject::new(
                "link_ends",
                "a link's tasks are set when it's made; remove it and make another",
            )));
        }
    }
    Ok(Ok(()))
}
