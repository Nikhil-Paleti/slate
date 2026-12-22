//! `/api/habits`: habits with their streaks, and their daily check-ins.
//!
//! Streaks depend on what day it is for the caller, so reads take
//! `?today=YYYY-MM-DD`; without it the server's day is used
//! (`SLATE_TIMEZONE`, with the day ending at 4 AM).

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, put};
use axum::{Json, Router};
use jiff::civil::Date;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Fields, create, not_found, remove, update};
use crate::auth::Caller;
use crate::engine::Engine;
use crate::error::{ApiError, ApiResult};
use crate::habits::{self, Filter, Tick};
use crate::model::Entity;

pub fn routes() -> Router<Engine> {
    Router::new()
        .route("/api/habits", get(list).post(post))
        .route("/api/habits/{id}", get(one).patch(patch).delete(delete))
        .route("/api/habits/{id}/checkins/{date}", put(check_in))
}

/// Days of check-ins `GET /api/habits/{id}` returns unless told otherwise:
/// a year, for the heat-map.
pub const HISTORY_DAYS: i64 = 371;

fn day(s: Option<&str>) -> ApiResult<Date> {
    match s {
        None => Ok(habits::server_today()),
        Some(s) => habits::parse_date(s).ok_or_else(|| {
            ApiError::BadRequest("today must be a YYYY-MM-DD date from 2000 to 2200".into())
        }),
    }
}

#[derive(Debug, Default, Deserialize)]
struct ListQuery {
    space: Option<String>,
    /// `true` for archived habits only, `all` for both; live ones by default.
    archived: Option<String>,
    today: Option<String>,
}

/// `GET /api/habits[?space=ID][&archived=true|all][&today=DATE]`.
async fn list(State(engine): State<Engine>, Query(q): Query<ListQuery>) -> ApiResult<Json<Value>> {
    let today = day(q.today.as_deref())?;
    let filter = Filter {
        space: q.space,
        spaces: None,
        archived: Some(q.archived.as_deref() == Some("true")),
        all: q.archived.as_deref() == Some("all"),
    };
    let habits = engine
        .db
        .call(move |c| Ok(habits::list(c, &filter, today)?))
        .await?;
    Ok(Json(
        json!({ "today": today.to_string(), "habits": habits }),
    ))
}

#[derive(Debug, Default, Deserialize)]
struct OneQuery {
    today: Option<String>,
    /// Days of check-ins to include, counting back from today.
    history: Option<i64>,
}

async fn fetch(engine: &Engine, id: String, today: Date, history: i64) -> ApiResult<Json<Value>> {
    let history = history.clamp(0, 5000);
    engine
        .db
        .call(move |c| Ok(habits::read(c, &id, today, Some(history))?))
        .await?
        .map(Json)
        .ok_or_else(|| not_found(Entity::Habit))
}

/// `GET /api/habits/{id}[?today=DATE][&history=DAYS]`.
async fn one(
    State(engine): State<Engine>,
    Path(id): Path<String>,
    Query(q): Query<OneQuery>,
) -> ApiResult<Json<Value>> {
    let today = day(q.today.as_deref())?;
    fetch(&engine, id, today, q.history.unwrap_or(HISTORY_DAYS)).await
}

/// `POST /api/habits` with `space_id` and `name`; schedule defaults to
/// every day, target to 1, color and icon to "" (the app chooses), and the
/// start to today, as the web app does.
async fn post(
    State(engine): State<Engine>,
    caller: Caller,
    Query(q): Query<OneQuery>,
    Json(body): Json<Fields>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let today = day(q.today.as_deref())?;
    let defaults = [
        ("notes", json!("")),
        ("schedule", json!({"every": "day"})),
        ("target", json!(1)),
        ("archived", json!(false)),
        ("position", json!("")),
        ("color", json!("")),
        ("icon", json!("")),
        ("minutes", Value::Null),
        ("starts", json!(today.to_string())),
        ("deleted", json!(false)),
    ];
    let id = create(
        &engine,
        caller.author(),
        Entity::Habit,
        body,
        &defaults,
        &["space_id", "name"],
    )
    .await?;
    Ok((StatusCode::CREATED, fetch(&engine, id, today, 0).await?))
}

async fn patch(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
    Query(q): Query<OneQuery>,
    Json(body): Json<Fields>,
) -> ApiResult<Json<Value>> {
    let today = day(q.today.as_deref())?;
    update(&engine, caller.author(), Entity::Habit, id.clone(), body).await?;
    fetch(&engine, id, today, 0).await
}

async fn delete(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    remove(&engine, caller.author(), Entity::Habit, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Default, Deserialize)]
struct TickBody {
    count: Option<i64>,
    skipped: Option<bool>,
}

/// `PUT /api/habits/{id}/checkins/{date}` with `{"count": 1}` to tick,
/// `{"count": 0}` to undo or `{"skipped": true}` for a day off. Answers
/// with the habit and its stats.
async fn check_in(
    State(engine): State<Engine>,
    caller: Caller,
    Path((id, date)): Path<(String, String)>,
    Query(q): Query<OneQuery>,
    Json(body): Json<TickBody>,
) -> ApiResult<Json<Value>> {
    let date = habits::parse_date(&date).ok_or_else(|| {
        ApiError::BadRequest("the date must be YYYY-MM-DD, from 2000 to 2200".into())
    })?;
    if body.count.is_none() && body.skipped.is_none() {
        return Err(ApiError::BadRequest("send count, skipped or both".into()));
    }
    let today = day(q.today.as_deref())?.max(date);
    let tick = Tick {
        count: body.count,
        skipped: body.skipped,
    };
    let habit = id.clone();
    let found = engine
        .write(caller.author(), move |w| {
            habits::check_in(w, &habit, date, tick)
        })
        .await?;
    if !found {
        return Err(not_found(Entity::Habit));
    }
    fetch(&engine, id, today, 0).await
}

#[cfg(test)]
mod tests {
    use crate::testutil::TestApp;
    use axum::http::{Method, StatusCode};
    use serde_json::{Value, json};

    async fn setup() -> TestApp {
        let app = TestApp::new().await;
        app.post(
            "/api/spaces",
            json!({"id": "p", "name": "Personal", "key": "PER"}),
        )
        .await;
        let (status, h) = app
            .post(
                "/api/habits?today=2026-12-07",
                json!({"id": "piano", "space_id": "p", "name": "Piano"}),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{h}");
        assert_eq!(h["schedule"], json!({"every": "day"}));
        assert_eq!(h["space_key"], "PER");
        assert_eq!(h["stats"]["current"], 0);
        assert_eq!(h["starts"], "2026-12-07", "a new habit starts today");
        app
    }

    async fn tick(app: &TestApp, date: &str, body: Value) -> (StatusCode, Value) {
        app.request(
            Method::PUT,
            &format!("/api/habits/piano/checkins/{date}?today=2026-12-09"),
            Some(body),
        )
        .await
    }

    #[tokio::test]
    async fn ticking_builds_a_streak() {
        let app = setup().await;
        tick(&app, "2026-12-07", json!({"count": 1})).await;
        tick(&app, "2026-12-08", json!({"count": 1})).await;
        let (status, h) = tick(&app, "2026-12-09", json!({"count": 1})).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(h["stats"]["current"], 3);
        assert!(h["stats"]["today"]["done"].as_bool().unwrap());

        // Undo today: the streak is back to 2, still alive.
        let (_, h) = tick(&app, "2026-12-09", json!({"count": 0})).await;
        assert_eq!(h["stats"]["current"], 2);

        // Skipping clears the count.
        let (_, h) = tick(&app, "2026-12-08", json!({"skipped": true})).await;
        assert_eq!(h["stats"]["current"], 1);

        let (_, one) = app
            .get("/api/habits/piano?today=2026-12-09&history=7")
            .await;
        assert_eq!(
            one["checkins"],
            json!([
                {"date": "2026-12-07", "count": 1, "skipped": false},
                {"date": "2026-12-08", "count": 0, "skipped": true},
            ])
        );

        // Two ticks of one day are one row: the id is the habit and the day.
        let (_, pull) = app.get("/api/sync/pull?since=0").await;
        let ids: std::collections::BTreeSet<&str> = pull["changes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["entity"] == "checkin")
            .map(|c| c["id"].as_str().unwrap())
            .collect();
        assert_eq!(
            ids.into_iter().collect::<Vec<_>>(),
            ["piano_20261207", "piano_20261208", "piano_20261209"]
        );
    }

    #[tokio::test]
    async fn lists_and_archives() {
        let app = setup().await;
        let (_, list) = app.get("/api/habits?today=2026-12-07").await;
        assert_eq!(list["today"], "2026-12-07");
        assert_eq!(list["habits"].as_array().unwrap().len(), 1);

        let (status, h) = app
            .request(
                Method::PATCH,
                "/api/habits/piano",
                Some(json!({"archived": true, "schedule": {"days": [5, 1]}})),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(h["schedule"], json!({"days": [1, 5]}));
        let (_, list) = app.get("/api/habits").await;
        assert_eq!(list["habits"], json!([]));
        let (_, list) = app.get("/api/habits?archived=true").await;
        assert_eq!(list["habits"].as_array().unwrap().len(), 1);
        let (_, list) = app.get("/api/habits?archived=all&space=p").await;
        assert_eq!(list["habits"].as_array().unwrap().len(), 1);

        let (status, _) = app.request(Method::DELETE, "/api/habits/piano", None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (_, list) = app.get("/api/habits?archived=all").await;
        assert_eq!(list["habits"], json!([]));
        let (status, _) = tick(&app, "2026-12-07", json!({"count": 1})).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn color_and_icon() {
        let app = setup().await;
        let (_, h) = app.get("/api/habits/piano?today=2026-12-07").await;
        assert_eq!(
            (h["color"].as_str(), h["icon"].as_str()),
            (Some(""), Some(""))
        );

        let (status, h) = app
            .request(
                Method::PATCH,
                "/api/habits/piano?today=2026-12-07",
                Some(json!({"color": "pink", "icon": "music"})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{h}");
        assert_eq!(
            (h["color"].as_str(), h["icon"].as_str()),
            (Some("pink"), Some("music"))
        );

        let (status, h) = app
            .post(
                "/api/habits?today=2026-12-07",
                json!({"space_id": "p", "name": "Read", "color": "blue", "icon": "book"}),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{h}");
        assert_eq!(h["color"], "blue");

        for bad in [json!({"color": "#0090ff"}), json!({"icon": "Book"})] {
            let (status, _) = app
                .request(Method::PATCH, "/api/habits/piano", Some(bad))
                .await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        }
    }

    #[tokio::test]
    async fn bad_input() {
        let app = setup().await;
        let (status, _) = tick(&app, "dec-7", json!({"count": 1})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, _) = tick(&app, "2026-12-07", json!({})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, body) = tick(&app, "2026-12-07", json!({"count": -2})).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        let (status, _) = app
            .post(
                "/api/habits",
                json!({"space_id": "p", "name": "Run", "schedule": {"per_week": 9}}),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        let (status, _) = app.get("/api/habits?today=tomorrow").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn far_off_dates_are_refused() {
        let app = setup().await;
        tick(&app, "2026-12-07", json!({"count": 1})).await;
        for date in ["9999-12-31", "2201-01-01", "1999-12-31", "0001-01-01"] {
            for uri in [
                format!("/api/habits?today={date}"),
                format!("/api/habits/piano?today={date}"),
            ] {
                let (status, body) = app.get(&uri).await;
                assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}: {body}");
            }
            let (status, body) = tick(&app, date, json!({"count": 1})).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "check-in {date}: {body}");
        }
        for date in ["2000-01-01", "2200-12-31"] {
            let (status, body) = app.get(&format!("/api/habits/piano?today={date}")).await;
            assert_eq!(status, StatusCode::OK, "{date}: {body}");
        }
    }
}
