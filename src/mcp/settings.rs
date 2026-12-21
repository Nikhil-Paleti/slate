//! `update_settings`: the owner's settings that every space shares.

use serde_json::{Value, json};

use super::tools::{Ctx, ToolError, ToolResult};
use super::write::in_write;
use crate::model::{Entity, MAX_ARCHIVE_DAYS, SETTINGS_ID};

pub fn update_settings_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "archive_after_days": {
                "type": ["integer", "null"],
                "minimum": 1,
                "maximum": MAX_ARCHIVE_DAYS,
                "description": "Archive done or canceled tasks, notes and projects once they've been closed this many days. One setting for every space; null turns it off. Set it only when the owner asks."
            }
        },
        "required": ["archive_after_days"],
        "additionalProperties": false
    })
}

/// `update_settings`.
pub async fn update_settings(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let days = args["archive_after_days"].clone();
    in_write(ctx, move |w, names| {
        if names.limited {
            return Err(ToolError(
                "settings cover every space, and you may only change your own spaces".into(),
            ));
        }
        w.set(Entity::Setting, SETTINGS_ID, "archive_after_days", days)
            .map_err(ToolError::from)
    })
    .await?;
    Ok(ctx
        .engine
        .db
        .call(|c| Ok(crate::rest::settings::read(c)?))
        .await?)
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{seed, tool, tool_error};
    use crate::testutil::TestApp;
    use serde_json::json;

    #[tokio::test]
    async fn sets_and_clears_the_archive_delay() {
        let app = TestApp::new().await;
        seed(&app).await;
        let s = tool(&app, "update_settings", json!({"archive_after_days": 90})).await;
        assert_eq!(s["archive_after_days"], 90);
        let context = tool(&app, "get_context", json!({})).await;
        assert_eq!(context["settings"]["archive_after_days"], 90);
        let s = tool(&app, "update_settings", json!({"archive_after_days": null})).await;
        assert!(s["archive_after_days"].is_null());
        let msg = tool_error(&app, "update_settings", json!({"archive_after_days": 0})).await;
        assert!(msg.contains("archive_after_days"), "{msg}");
    }
}
