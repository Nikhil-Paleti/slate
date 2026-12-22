//! A further area of a topic, task or note: one area and one of them, set
//! once.

use rusqlite::{OptionalExtension, Transaction};
use serde_json::Value;

use super::Checked;
use crate::model::Reject;

/// Checks a change to `field` of the pair `id`.
pub fn check(tx: &Transaction<'_>, id: &str, field: &str, value: &Value) -> Checked {
    if !matches!(field, "interest_id" | "project_id" | "task_id") {
        return Ok(Ok(()));
    }
    let row: Option<(Option<String>, bool)> = tx
        .query_row(
            &format!(
                "SELECT {field}, CASE ?2 WHEN 'project_id' THEN task_id IS NOT NULL
                                         WHEN 'task_id' THEN project_id IS NOT NULL
                                         ELSE 0 END
                 FROM areaitems WHERE id = ?1"
            ),
            [id, field],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((now, taken)) = row else {
        return Ok(Ok(()));
    };
    // Its id comes from both ends, so they're set once: the same area added
    // on two devices is one row, and another area is another row.
    if taken || now.is_some_and(|n| Some(n.as_str()) != value.as_str()) {
        return Ok(Err(Reject::new(
            "area_item_ends",
            "what an area holds is set when it's added; remove it and add another",
        )));
    }
    Ok(Ok(()))
}
