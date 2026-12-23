//! `update_settings`: the owner's settings that every space shares.

use serde_json::{Value, json};

use super::tools::{Ctx, ToolError, ToolResult};
use super::write::in_write;
use crate::model::{Entity, MAX_ARCHIVE_DAYS, OPEN_IN, SETTINGS_ID, THEME_COLORS, TOPIC_VIEWS};

/// A choice from `of`, or null for the app's own.
fn choice(of: &[&str], what: &str) -> Value {
    let mut all: Vec<Value> = of.iter().map(|v| json!(v)).collect();
    all.push(Value::Null);
    json!({ "type": ["string", "null"], "enum": all, "description": what })
}

pub fn update_settings_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "archive_after_days": {
                "type": ["integer", "null"],
                "minimum": 1,
                "maximum": MAX_ARCHIVE_DAYS,
                "description": "Archive done or canceled tasks, notes and topics once they've been closed this many days. One setting for every space; null turns it off."
            },
            "evening_at": { "type": ["string", "null"], "description": "24-hour HH:MM: from then on Today offers to move what's left to tomorrow. null turns that off." },
            "week_start": { "type": ["integer", "null"], "minimum": 0, "maximum": 6, "description": "The day calendar weeks start on: 0 Sunday, 1 Monday, up to 6 Saturday. null is Monday." },
            "open_in": choice(OPEN_IN, "How a task or note opens in the app: page is the whole page, side the bar beside the list. null is the whole page."),
            "topic_view": choice(TOPIC_VIEWS, "The view topics open in. null is the canvas."),
            "expand_subtasks": { "type": "boolean", "description": "Whether a list and a board show subtasks without opening their task first. false starts them folded, under a count of the done ones." },
            "theme_color": choice(THEME_COLORS, "The app's color on every device. null is blue.")
        },
        "additionalProperties": false
    })
}

/// `update_settings`: sets the fields given, all or nothing.
pub async fn update_settings(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let fields = args.as_object().cloned().unwrap_or_default();
    if fields.is_empty() {
        return Err(ToolError("nothing to change".into()));
    }
    in_write(ctx, move |w, names| {
        if names.limited {
            return Err(ToolError(
                "settings cover every space, and you may only change your own spaces".into(),
            ));
        }
        for (field, value) in fields {
            w.set(Entity::Setting, SETTINGS_ID, &field, value)?;
        }
        Ok(())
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

    #[tokio::test]
    async fn starts_subtasks_expanded_or_folded() {
        let app = TestApp::new().await;
        seed(&app).await;
        let s = tool(&app, "update_settings", json!({"expand_subtasks": true})).await;
        assert_eq!(s["expand_subtasks"], true);
        let context = tool(&app, "get_context", json!({})).await;
        assert_eq!(context["settings"]["expand_subtasks"], true);
        let msg = tool_error(&app, "update_settings", json!({"expand_subtasks": null})).await;
        assert!(msg.contains("expand_subtasks"), "{msg}");
    }

    #[tokio::test]
    async fn sets_several_at_once_or_none() {
        let app = TestApp::new().await;
        seed(&app).await;
        let s = tool(
            &app,
            "update_settings",
            json!({"evening_at": "21:00", "week_start": 0, "open_in": "side",
                   "topic_view": "list", "theme_color": "green"}),
        )
        .await;
        assert_eq!(
            (&s["evening_at"], &s["week_start"], &s["theme_color"]),
            (&json!("21:00"), &json!(0), &json!("green"))
        );
        let msg = tool_error(
            &app,
            "update_settings",
            json!({"evening_at": "20:00", "theme_color": "beige"}),
        )
        .await;
        assert!(msg.contains("theme_color"), "{msg}");
        let context = tool(&app, "get_context", json!({})).await;
        assert_eq!(context["settings"]["evening_at"], "21:00", "nothing saved");
        let msg = tool_error(&app, "update_settings", json!({})).await;
        assert!(msg.contains("nothing to change"), "{msg}");
    }
}
