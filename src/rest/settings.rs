//! `/api/v2/settings`: his settings for planning a day, one row for all his
//! devices. Every field is null until he sets it, or false for a switch;
//! slate has no defaults.

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};

use super::Fields;
use crate::auth::Caller;
use crate::engine::Engine;
use crate::error::ApiResult;
use crate::model::{Entity, SETTINGS_ID};

pub fn routes() -> Router<Engine> {
    Router::new().route("/api/v2/settings", get(one).patch(patch))
}

/// The settings, with null for each one he hasn't set, and false for a switch.
pub fn read(c: &Connection) -> rusqlite::Result<Value> {
    let row = c
        .query_row(
            "SELECT * FROM settings WHERE id = ?1 AND deleted = 0",
            [SETTINGS_ID],
            |r| {
                Ok(json!({
                    "evening_at": r.get::<_, Option<String>>("evening_at")?,
                    "week_start": r.get::<_, Option<i64>>("week_start")?,
                    "archive_after_days": r.get::<_, Option<i64>>("archive_after_days")?,
                    "open_in": r.get::<_, Option<String>>("open_in")?,
                    "topic_view": r.get::<_, Option<String>>("topic_view")?,
                    "space_view": r.get::<_, Option<String>>("space_view")?,
                    "theme_color": r.get::<_, Option<String>>("theme_color")?,
                    "file_max_mb": r.get::<_, Option<i64>>("file_max_mb")?,
                    "remove_files_after_days": r.get::<_, Option<i64>>("remove_files_after_days")?,
                    "expand_subtasks": r.get::<_, bool>("expand_subtasks")?,
                }))
            },
        )
        .optional()?;
    Ok(row.unwrap_or_else(|| {
        json!({
            "evening_at": null, "week_start": null, "archive_after_days": null,
            "open_in": null, "topic_view": null, "space_view": null, "theme_color": null,
            "file_max_mb": null, "remove_files_after_days": null, "expand_subtasks": false,
        })
    }))
}

async fn one(State(engine): State<Engine>) -> ApiResult<Json<Value>> {
    Ok(Json(engine.db.call(|c| Ok(read(c)?)).await?))
}

/// `PATCH /api/v2/settings {"evening_at": "21:00", "week_start": 0}`: sets the fields given,
/// all or nothing; null clears one.
async fn patch(
    State(engine): State<Engine>,
    caller: Caller,
    Json(body): Json<Fields>,
) -> ApiResult<Json<Value>> {
    engine
        .write(caller.author(), move |w| {
            for (field, value) in body {
                if field == "id" || field == "deleted" {
                    continue;
                }
                w.set(Entity::Setting, SETTINGS_ID, &field, value)?;
            }
            Ok(())
        })
        .await?;
    Ok(Json(engine.db.call(|c| Ok(read(c)?)).await?))
}

#[cfg(test)]
mod tests {
    use crate::testutil::TestApp;
    use axum::http::{Method, StatusCode};
    use serde_json::json;

    #[tokio::test]
    async fn settings_start_empty_and_keep_what_he_sets() {
        let app = TestApp::new().await;
        let (status, s) = app.get("/api/v2/settings").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            s,
            json!({"evening_at": null, "week_start": null, "archive_after_days": null, "open_in": null, "topic_view": null, "space_view": null, "theme_color": null, "file_max_mb": null, "remove_files_after_days": null, "expand_subtasks": false})
        );

        let (status, s) = app
            .request(
                Method::PATCH,
                "/api/v2/settings",
                Some(json!({"evening_at": "21:30"})),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(s["evening_at"], "21:30");

        let (status, e) = app
            .request(
                Method::PATCH,
                "/api/v2/settings",
                Some(json!({"evening_at": "9pm"})),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(e["error"]["code"], "invalid_value");
        let (_, s) = app.get("/api/v2/settings").await;
        assert_eq!(s["evening_at"], "21:30");

        let (_, e) = app
            .request(
                Method::PATCH,
                "/api/v2/settings",
                Some(json!({"bedtime": "23:00"})),
            )
            .await;
        assert_eq!(e["error"]["code"], "unknown_field");

        let (_, s) = app
            .request(
                Method::PATCH,
                "/api/v2/settings",
                Some(json!({"evening_at": null})),
            )
            .await;
        assert_eq!(s["evening_at"], json!(null));

        let (_, s) = app
            .request(
                Method::PATCH,
                "/api/v2/settings",
                Some(json!({"week_start": 0})),
            )
            .await;
        assert_eq!(s["week_start"], 0);
        let (status, _) = app
            .request(
                Method::PATCH,
                "/api/v2/settings",
                Some(json!({"week_start": 7})),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

        let (_, s) = app
            .request(
                Method::PATCH,
                "/api/v2/settings",
                Some(json!({"archive_after_days": 90})),
            )
            .await;
        assert_eq!(s["archive_after_days"], 90);
        for bad in [json!(0), json!(-1), json!(4000), json!("90")] {
            let (status, _) = app
                .request(
                    Method::PATCH,
                    "/api/v2/settings",
                    Some(json!({ "archive_after_days": bad })),
                )
                .await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
        }
        let (_, s) = app
            .request(
                Method::PATCH,
                "/api/v2/settings",
                Some(json!({"archive_after_days": null})),
            )
            .await;
        assert_eq!(s["archive_after_days"], json!(null));

        let (_, s) = app
            .request(
                Method::PATCH,
                "/api/v2/settings",
                Some(json!({"open_in": "side"})),
            )
            .await;
        assert_eq!(s["open_in"], "side");
        let (status, _) = app
            .request(
                Method::PATCH,
                "/api/v2/settings",
                Some(json!({"open_in": "popup"})),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

        let views = json!({"topic_view": "list", "space_view": "tasks"});
        let (_, s) = app
            .request(Method::PATCH, "/api/v2/settings", Some(views))
            .await;
        assert_eq!(
            (&s["topic_view"], &s["space_view"]),
            (&json!("list"), &json!("tasks"))
        );
        assert_eq!(s["open_in"], "side", "the rest stay");

        let theme = json!({"theme_color": "green"});
        let (_, s) = app
            .request(Method::PATCH, "/api/v2/settings", Some(theme))
            .await;
        assert_eq!(s["theme_color"], "green");

        let open = json!({"expand_subtasks": true});
        let (_, s) = app
            .request(Method::PATCH, "/api/v2/settings", Some(open))
            .await;
        assert_eq!(s["expand_subtasks"], true);
        let (status, _) = app
            .request(
                Method::PATCH,
                "/api/v2/settings",
                Some(json!({"expand_subtasks": "yes"})),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
}
