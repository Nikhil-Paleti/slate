//! Canvases: one per topic or space, named after it.

use serde_json::Value;

use super::Checked;
use crate::engine::canvas_id;
use crate::model::Reject;

/// Checks a change to `field` of the canvas `id`.
pub fn check(id: &str, field: &str, value: &Value) -> Checked {
    // A topic or a space has one canvas, named after it, so devices
    // that make it apart make the same row.
    if matches!(field, "topic_id" | "space_id") {
        if let Some(home) = value.as_str() {
            if id != canvas_id(home) {
                return Ok(Err(Reject::new(
                    "canvas_id",
                    "a canvas's id is canvas_<its topic's or space's id>",
                )));
            }
        }
    }
    Ok(Ok(()))
}
