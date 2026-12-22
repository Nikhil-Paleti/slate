//! Time tracking. Several tasks can be timed at once, one timer each:
//!
//! - `GET /api/timer`: every running timer, and the one started last.
//! - `POST /api/tasks/{id or WRK-12}/timer`: starts one on a task beside
//!   the others, or with `"switch": true` stops them first.
//! - `POST /api/tasks/{id}/timer/stop`: stops that task's timer.
//! - `POST /api/timer/stop`: stops them all.
//!
//! Entries can also be added by hand and fixed after the fact:
//! `POST /api/tasks/{id}/time`, `PATCH`/`DELETE /api/time/{id}`, and
//! `GET /api/time?from=DATE&to=DATE` lists the time spent on those days:
//! `total_ms` counts each entry in full, and `clock_ms` counts overlapping
//! timers once.
//! `GET /api/tasks/{id}` lists a task's entries as `time_entries`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Fields, create, not_found, remove, tasks};
use crate::auth::Caller;
use crate::engine::Engine;
use crate::error::{ApiError, ApiResult};
use crate::habits::{parse_date, server_today};
use crate::model::Entity;
use crate::timer;

pub fn routes() -> Router<Engine> {
    Router::new()
        .route("/api/timer", get(running))
        .route("/api/timer/stop", post(stop))
        .route("/api/tasks/{id}/timer", post(start))
        .route("/api/tasks/{id}/timer/stop", post(stop_one))
        .route("/api/tasks/{id}/time", post(add))
        .route("/api/time", get(report))
        .route("/api/time/{id}", patch(edit).delete(delete))
}

async fn fetch(engine: &Engine, id: String) -> ApiResult<Value> {
    engine
        .db
        .call(move |c| Ok(timer::read(c, &id)?))
        .await?
        .ok_or_else(|| not_found(Entity::TimeEntry))
}

async fn fetch_all(engine: &Engine, ids: Vec<String>) -> ApiResult<Vec<Value>> {
    let mut out = Vec::new();
    for id in ids {
        out.push(fetch(engine, id).await?);
    }
    Ok(out)
}

/// `GET /api/timer`: `{"timers": [running entries, newest first],
/// "running": the newest or null}`.
async fn running(State(engine): State<Engine>) -> ApiResult<Json<Value>> {
    let timers = engine.db.call(|c| Ok(timer::running_all(c)?)).await?;
    let newest = timers.first().cloned();
    Ok(Json(json!({ "timers": timers, "running": newest })))
}

#[derive(Debug, Default, Deserialize)]
struct StartBody {
    #[serde(default)]
    note: String,
    #[serde(default)]
    switch: bool,
}

/// `POST /api/tasks/{id or WRK-12}/timer`, optionally with a `note`, and
/// `switch` to stop the other timers. A task already timed keeps its
/// entry. Returns `{"started": entry, "stopped": [entries it stopped]}`.
async fn start(
    State(engine): State<Engine>,
    caller: Caller,
    Path(task): Path<String>,
    body: Option<Json<StartBody>>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let task = tasks::resolve(&engine, task).await?;
    let StartBody { note, switch } = body.map(|b| b.0).unwrap_or_default();
    let (id, stopped) = engine
        .write(caller.author(), move |w| {
            timer::start(w, &task, timer::now_ms(), &note, switch)
        })
        .await?;
    let started = fetch(&engine, id).await?;
    let stopped = fetch_all(&engine, stopped).await?;
    Ok((
        StatusCode::CREATED,
        Json(json!({ "started": started, "stopped": stopped })),
    ))
}

/// `POST /api/timer/stop`: stops every timer. `{"stopped": the first entry
/// or null, "all": [every entry it stopped]}`.
async fn stop(State(engine): State<Engine>, caller: Caller) -> ApiResult<Json<Value>> {
    let stopped = engine
        .write(caller.author(), |w| timer::stop(w, timer::now_ms()))
        .await?;
    let all = fetch_all(&engine, stopped).await?;
    Ok(Json(json!({ "stopped": all.first(), "all": all })))
}

/// `POST /api/tasks/{id or WRK-12}/timer/stop`: stops that task's timer
/// and leaves the others. `{"stopped": entry or null}`.
async fn stop_one(
    State(engine): State<Engine>,
    caller: Caller,
    Path(task): Path<String>,
) -> ApiResult<Json<Value>> {
    let task = tasks::resolve(&engine, task).await?;
    let stopped = engine
        .write(caller.author(), move |w| {
            timer::stop_task(w, &task, timer::now_ms())
        })
        .await?;
    let stopped = fetch_all(&engine, stopped).await?;
    Ok(Json(json!({ "stopped": stopped.into_iter().next() })))
}

fn time_field(body: &Fields, field: &str) -> ApiResult<Option<i64>> {
    match body.get(field) {
        None => Ok(None),
        Some(v) => v.as_i64().map(Some).ok_or_else(|| {
            ApiError::BadRequest(format!("{field} must be a time in Unix milliseconds"))
        }),
    }
}

/// `POST /api/tasks/{id or WRK-12}/time` with `started_at` and `ended_at`
/// (Unix ms), and optionally `note`: time added by hand.
async fn add(
    State(engine): State<Engine>,
    caller: Caller,
    Path(task): Path<String>,
    Json(mut body): Json<Fields>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let task = tasks::resolve(&engine, task).await?;
    let (Some(started), Some(ended)) = (
        time_field(&body, "started_at")?,
        time_field(&body, "ended_at")?,
    ) else {
        return Err(ApiError::BadRequest(
            "started_at and ended_at are required; start a timer with POST /api/tasks/{id}/timer"
                .into(),
        ));
    };
    timer::check_span(started, Some(ended), timer::now_ms())?;
    // The end goes in before the start, so the entry never looks like a
    // running timer.
    let mut fields = Fields::new();
    fields.insert("task_id".into(), json!(task));
    fields.insert("ended_at".into(), json!(ended));
    body.remove("task_id");
    body.remove("ended_at");
    fields.extend(body);
    let defaults = [("note", json!("")), ("deleted", json!(false))];
    let id = create(
        &engine,
        caller.author(),
        Entity::TimeEntry,
        fields,
        &defaults,
        &[],
    )
    .await?;
    Ok((StatusCode::CREATED, Json(fetch(&engine, id).await?)))
}

/// `PATCH /api/time/{id}` with `started_at`, `ended_at`, `note` or
/// `task_id`. A stopped entry can't be set running again; start a timer.
async fn edit(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
    Json(mut body): Json<Fields>,
) -> ApiResult<Json<Value>> {
    if body.get("ended_at").is_some_and(Value::is_null) {
        return Err(ApiError::BadRequest(
            "ended_at can't be cleared; start a timer instead".into(),
        ));
    }
    if let Some(task) = body.get("task_id").and_then(Value::as_str) {
        let task = tasks::resolve(&engine, task.to_owned()).await?;
        body.insert("task_id".into(), json!(task));
    }
    let started = time_field(&body, "started_at")?;
    let ended = time_field(&body, "ended_at")?;
    let key = id.clone();
    let found = engine
        .write(caller.author(), move |w| {
            let Some((was_started, was_ended)) = timer::span(w.tx(), &key)? else {
                return Ok(false);
            };
            let started = started.or(was_started).unwrap_or_default();
            timer::check_span(started, ended.or(was_ended), timer::now_ms())?;
            // Set the end before the start, as when adding.
            let mut fields: Vec<(String, Value)> = body.into_iter().collect();
            fields.sort_by_key(|(f, _)| f == "started_at");
            for (field, value) in fields {
                w.set(Entity::TimeEntry, &key, &field, value)?;
            }
            Ok(true)
        })
        .await?;
    if !found {
        return Err(not_found(Entity::TimeEntry));
    }
    Ok(Json(fetch(&engine, id).await?))
}

/// `DELETE /api/time/{id}`. Deleting the running timer stops it for good.
async fn delete(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    remove(&engine, caller.author(), Entity::TimeEntry, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Default, Deserialize)]
struct ReportQuery {
    /// First day, YYYY-MM-DD; today if left out.
    from: Option<String>,
    /// Last day, included; `from` if left out.
    to: Option<String>,
    /// Only this task (id or WRK-12).
    task: Option<String>,
}

/// `GET /api/time[?from=DATE][&to=DATE][&task=WRK-12]`: entries that
/// overlap those days, oldest first, with `in_range_ms` for the part inside
/// them and `total_ms` for all of it, `agent_ms` for the part agents'
/// entries ran. Days run 4 AM to 4 AM in the server's
/// time zone, like habits.
async fn report(
    State(engine): State<Engine>,
    Query(q): Query<ReportQuery>,
) -> ApiResult<Json<Value>> {
    let day = |s: Option<&str>| -> ApiResult<Option<jiff::civil::Date>> {
        s.map(|s| parse_date(s).ok_or_else(|| ApiError::BadRequest("dates are YYYY-MM-DD".into())))
            .transpose()
    };
    let from = day(q.from.as_deref())?.unwrap_or_else(server_today);
    let to = day(q.to.as_deref())?.unwrap_or(from);
    if to < from {
        return Err(ApiError::BadRequest("to is before from".into()));
    }
    if timer::too_long(from, to) {
        return Err(ApiError::BadRequest(format!(
            "a report covers at most {} days",
            timer::MAX_REPORT_DAYS
        )));
    }
    let task = match q.task {
        Some(i) => Some(tasks::resolve(&engine, i).await?),
        None => None,
    };
    let (start, end) = timer::days_ms(from, to)?;
    let (entries, total) = engine
        .db
        .call(move |c| Ok(timer::report(c, start, end, task.as_deref(), None)?))
        .await?;
    let clock = timer::clock_ms(&entries, start, end.min(timer::now_ms()));
    // Time on entries agents started or logged; the rest is the owner's.
    let agent_ms: i64 = entries
        .iter()
        .filter(|e| e["agent"].is_string())
        .filter_map(|e| e["in_range_ms"].as_i64())
        .sum();
    Ok(Json(json!({
        "from": from.to_string(),
        "to": to.to_string(),
        "total_ms": total,
        "agent_ms": agent_ms,
        "clock_ms": clock,
        "entries": entries,
    })))
}

#[cfg(test)]
mod tests {
    use crate::testutil::TestApp;
    use crate::timer::now_ms;
    use axum::http::{Method, StatusCode};
    use serde_json::{Value, json};

    const HOUR: i64 = 3_600_000;

    async fn setup() -> TestApp {
        fill(TestApp::new().await).await
    }

    /// The same, behind a login proxy that names agents.
    async fn setup_behind_proxy() -> TestApp {
        let mut app = TestApp::with_proxy().await;
        // The owner signed in himself, unless a test names someone else.
        app.router = app.router.layer(axum::middleware::map_request(
            |mut req: axum::http::Request<axum::body::Body>| async move {
                for (k, v) in [("x-auth-user", "Nikhil"), ("x-auth-scope", "read-write")] {
                    if !req.headers().contains_key(k) {
                        req.headers_mut().insert(k, v.parse().unwrap());
                    }
                }
                req
            },
        ));
        fill(app).await
    }

    async fn fill(app: TestApp) -> TestApp {
        app.post(
            "/api/spaces",
            json!({"id": "p", "name": "Personal", "key": "PER"}),
        )
        .await;
        app.post(
            "/api/projects",
            json!({"id": "home", "space_id": "p", "name": "Home"}),
        )
        .await;
        for (id, title, parent) in [
            ("a", "Paint", Value::Null),
            ("b", "Sand", json!("a")),
            ("c", "Taxes", Value::Null),
        ] {
            let (status, body) = app
                .post(
                    "/api/tasks",
                    json!({"id": id, "space_id": "p", "title": title,
                           "parent_id": parent, "project_id": "home"}),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{body}");
        }
        app
    }

    #[tokio::test]
    async fn timers_run_side_by_side() {
        let app = setup().await;
        let (_, none) = app.get("/api/timer").await;
        assert_eq!(none["running"], Value::Null);
        assert_eq!(none["timers"], json!([]));

        let (status, first) = app
            .post("/api/tasks/PER-1/timer", json!({"note": "first coat"}))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{first}");
        assert_eq!(first["started"]["task"], "PER-1");
        assert_eq!(first["started"]["running"], true);
        assert_eq!(first["started"]["note"], "first coat");
        assert_eq!(first["stopped"], json!([]));

        let (_, task) = app.get("/api/tasks/PER-1").await;
        assert_eq!(task["time"]["running"], true);
        assert_eq!(task["time_entries"].as_array().unwrap().len(), 1);

        // Starting another runs beside the first; no body is fine.
        let (status, second) = app.request(Method::POST, "/api/tasks/c/timer", None).await;
        assert_eq!(status, StatusCode::CREATED, "{second}");
        assert_eq!(second["stopped"], json!([]));
        let (_, now) = app.get("/api/timer").await;
        assert_eq!(now["running"]["task"], "PER-3", "the newest");
        let tasks: Vec<_> = now["timers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["task"].clone())
            .collect();
        assert_eq!(tasks, [json!("PER-3"), json!("PER-1")]);

        // Starting a timed task again keeps its entry.
        let (_, again) = app.post("/api/tasks/PER-1/timer", json!({})).await;
        assert_eq!(again["started"]["id"], first["started"]["id"]);

        // Stopping one task leaves the other.
        let (_, one) = app.post("/api/tasks/PER-1/timer/stop", json!({})).await;
        assert_eq!(one["stopped"]["task"], "PER-1");
        let (_, none) = app.post("/api/tasks/PER-1/timer/stop", json!({})).await;
        assert_eq!(none["stopped"], Value::Null, "PER-1 isn't timed now");
        let (_, now) = app.get("/api/timer").await;
        assert_eq!(now["timers"].as_array().unwrap().len(), 1);

        // Switching stops the others.
        let (_, switched) = app
            .post("/api/tasks/PER-2/timer", json!({"switch": true}))
            .await;
        assert_eq!(switched["stopped"][0]["task"], "PER-3");
        assert_eq!(switched["stopped"][0]["running"], false);

        app.post("/api/tasks/PER-1/timer", json!({})).await;
        let (_, stopped) = app.post("/api/timer/stop", json!({})).await;
        assert_eq!(
            stopped["all"].as_array().unwrap().len(),
            2,
            "stops them all"
        );
        let (_, after) = app.post("/api/timer/stop", json!({})).await;
        assert_eq!(after["stopped"], Value::Null, "nothing left to stop");
        let (_, none) = app.get("/api/timer").await;
        assert_eq!(none["running"], Value::Null);

        let (status, _) = app.post("/api/tasks/PER-9/timer", json!({})).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn the_timer_follows_status() {
        let app = setup().await;
        let set = |task: &'static str, status: &'static str| {
            let app = &app;
            async move {
                let (code, body) = app
                    .request(
                        Method::PATCH,
                        &format!("/api/tasks/{task}"),
                        Some(json!({ "status": status, "estimate": 30 })),
                    )
                    .await;
                assert_eq!(code, StatusCode::OK, "{body}");
                let (_, now) = app.get("/api/timer").await;
                now["running"]["task"].clone()
            }
        };
        let timed = |task: &'static str| {
            let app = &app;
            async move {
                let (_, t) = app.get(&format!("/api/tasks/{task}")).await;
                t["time"]["running"] == true
            }
        };
        // In progress starts it; another task there starts its own too.
        assert_eq!(set("PER-1", "in_progress").await, "PER-1");
        assert_eq!(set("PER-3", "in_progress").await, "PER-3");
        assert!(timed("PER-1").await, "PER-1 keeps running beside PER-3");
        // Done stops that task's timer and leaves the other.
        assert_eq!(set("PER-1", "done").await, "PER-3");
        assert!(!timed("PER-1").await);
        assert_eq!(
            set("PER-2", "done").await,
            "PER-3",
            "untimed: nothing stops"
        );
        // Back to todo leaves it running, so In progress again keeps that entry.
        assert_eq!(set("PER-3", "todo").await, "PER-3");
        assert_eq!(set("PER-3", "in_progress").await, "PER-3");
        assert_eq!(set("PER-3", "in_progress").await, "PER-3");
        let (_, task) = app.get("/api/tasks/PER-3").await;
        assert_eq!(task["time_entries"].as_array().unwrap().len(), 1);
        // Canceled stops it.
        assert_eq!(set("PER-3", "canceled").await, Value::Null);
        // Other edits leave the timer alone.
        let (code, _) = app
            .request(
                Method::PATCH,
                "/api/tasks/PER-2",
                Some(json!({ "title": "Renamed" })),
            )
            .await;
        assert_eq!(code, StatusCode::OK);
        let (_, now) = app.get("/api/timer").await;
        assert_eq!(now["running"], Value::Null);
    }

    #[tokio::test]
    async fn totals_add_up_to_parents_and_projects() {
        let app = setup().await;
        let now = now_ms();
        let add = |task: &'static str, hours: i64| {
            let app = &app;
            async move {
                let (status, body) = app
                    .post(
                        &format!("/api/tasks/{task}/time"),
                        json!({"started_at": now - hours * HOUR - HOUR,
                               "ended_at": now - HOUR, "note": "by hand"}),
                    )
                    .await;
                assert_eq!(status, StatusCode::CREATED, "{body}");
                body
            }
        };
        let entry = add("PER-1", 2).await;
        assert_eq!(entry["duration_ms"], 2 * HOUR);
        assert_eq!(entry["running"], false);
        add("PER-2", 1).await;
        add("PER-3", 3).await;

        let (_, a) = app.get("/api/tasks/PER-1").await;
        assert_eq!(a["time"]["own_ms"], 2 * HOUR);
        assert_eq!(a["time"]["total_ms"], 3 * HOUR, "the subtask's hour counts");
        assert_eq!(a["time"]["running"], false);
        let (_, list) = app.get("/api/tasks?parent=none&sort=created").await;
        assert_eq!(list["tasks"][0]["time"]["total_ms"], 3 * HOUR);
        let (_, home) = app.get("/api/projects/home").await;
        assert_eq!(home["time_ms"], 6 * HOUR);

        // A deleted subtask's time drops out.
        app.request(Method::DELETE, "/api/tasks/PER-2", None).await;
        let (_, a) = app.get("/api/tasks/PER-1").await;
        assert_eq!(a["time"]["total_ms"], 2 * HOUR);
        // Manual entries don't touch the running timer.
        let (_, t) = app.get("/api/timer").await;
        assert_eq!(t["running"], Value::Null);
    }

    #[tokio::test]
    async fn fix_and_delete_entries() {
        let app = setup().await;
        let now = now_ms();
        let (_, e) = app
            .post(
                "/api/tasks/PER-1/time",
                json!({"started_at": now - 2 * HOUR, "ended_at": now - HOUR}),
            )
            .await;
        let url = format!("/api/time/{}", e["id"].as_str().unwrap());

        let (status, fixed) = app
            .request(
                Method::PATCH,
                &url,
                Some(json!({"started_at": now - 3 * HOUR, "note": "longer", "task_id": "PER-3"})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{fixed}");
        assert_eq!(fixed["duration_ms"], 2 * HOUR);
        assert_eq!(fixed["task"], "PER-3");

        for (body, code) in [
            (json!({"started_at": now}), StatusCode::UNPROCESSABLE_ENTITY),
            (
                json!({"ended_at": now + 10 * HOUR}),
                StatusCode::UNPROCESSABLE_ENTITY,
            ),
            (json!({"ended_at": null}), StatusCode::BAD_REQUEST),
            (json!({"ended_at": "noon"}), StatusCode::BAD_REQUEST),
        ] {
            let (status, out) = app.request(Method::PATCH, &url, Some(body.clone())).await;
            assert_eq!(status, code, "{body} -> {out}");
        }

        let (status, _) = app.request(Method::DELETE, &url, None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, _) = app
            .request(Method::PATCH, &url, Some(json!({"note": "x"})))
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (_, c) = app.get("/api/tasks/PER-3").await;
        assert_eq!(c["time"]["own_ms"], 0);

        let (status, _) = app
            .post("/api/tasks/PER-1/time", json!({"started_at": now - HOUR}))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "an end is needed");
        let (status, _) = app
            .post(
                "/api/tasks/PER-1/time",
                json!({"started_at": now, "ended_at": now - HOUR}),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn report_gives_clock_time_when_timers_overlap() {
        let app = setup().await;
        let now = now_ms();
        // Two hours on PER-1 and one on PER-2 inside them, both ended an
        // hour ago, so they fall in today or yesterday.
        for (task, from, to) in [("PER-1", 3 * HOUR, HOUR), ("PER-2", 2 * HOUR, HOUR)] {
            let (status, body) = app
                .post(
                    &format!("/api/tasks/{task}/time"),
                    json!({"started_at": now - from, "ended_at": now - to}),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{body}");
        }
        let today = crate::habits::server_today();
        let (_, r) = app
            .get(&format!(
                "/api/time?from={}&to={today}",
                today.yesterday().unwrap()
            ))
            .await;
        assert_eq!(r["total_ms"], 3 * HOUR, "each task in full");
        assert_eq!(r["clock_ms"], 2 * HOUR, "the overlap once");
    }

    #[tokio::test]
    async fn report_counts_the_part_inside_the_days() {
        let app = setup().await;
        let today = crate::habits::server_today();
        let yesterday = today.yesterday().unwrap();
        let before = yesterday.yesterday().unwrap();
        let (start, _) = crate::timer::days_ms(yesterday, yesterday).unwrap();
        // Two hours that started an hour before yesterday began.
        app.post(
            "/api/tasks/PER-1/time",
            json!({"started_at": start - HOUR, "ended_at": start + HOUR}),
        )
        .await;
        let (status, _) = app.get("/api/time?from=2020-01-01&to=2026-01-01").await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "years at once are refused");
        let (status, r) = app.get(&format!("/api/time?from={yesterday}")).await;
        assert_eq!(status, StatusCode::OK, "{r}");
        assert_eq!(r["from"], yesterday.to_string());
        assert_eq!(r["to"], yesterday.to_string());
        assert_eq!(r["entries"].as_array().unwrap().len(), 1);
        assert_eq!(r["entries"][0]["duration_ms"], 2 * HOUR);
        assert_eq!(r["entries"][0]["in_range_ms"], HOUR);
        assert_eq!(r["total_ms"], HOUR);

        let (_, both) = app
            .get(&format!(
                "/api/time?from={before}&to={yesterday}&task=PER-1"
            ))
            .await;
        assert_eq!(both["total_ms"], 2 * HOUR);
        let (_, other) = app
            .get(&format!("/api/time?from={before}&to={today}&task=PER-3"))
            .await;
        assert_eq!(other["entries"], json!([]));
        let (_, empty_today) = app.get("/api/time").await;
        assert_eq!(empty_today["from"], today.to_string());
        let (status, _) = app
            .get(&format!("/api/time?from={today}&to={yesterday}"))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn only_an_agents_tool_call_marks_an_entry() {
        let app = setup_behind_proxy().await;
        let token = |agent: &'static str| {
            [
                ("x-auth-user", "Nikhil"),
                ("x-auth-agent", agent),
                ("x-auth-scope", "read-write"),
            ]
        };
        let now = now_ms();
        // His CLI uses a token too, but over REST: his own time.
        let (status, cli) = app
            .request_with(
                Method::POST,
                "/api/tasks/a/time",
                Some(json!({"started_at": now - 3 * HOUR, "ended_at": now - 2 * HOUR})),
                &token("mac-cli"),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{cli}");
        assert_eq!(cli["agent"], Value::Null);
        // An agent's tool call over MCP names the agent.
        let (status, r) = app
            .request_with(
                Method::POST,
                "/mcp",
                Some(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                            "params": {"name": "log_time", "arguments": {"id": "PER-1", "minutes": 20}}})),
                &token("Claude"),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{r}");
        // From yesterday: just after 4 AM, when the day turns, some of the
        // 20 minutes are the day before's.
        let today = crate::habits::server_today();
        let (_, report) = app
            .get(&format!(
                "/api/time?from={}&to={today}",
                today.yesterday().unwrap()
            ))
            .await;
        let made = report["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["agent"] == "Claude")
            .cloned()
            .expect("the agent's entry");
        // He fixing its times leaves it the agent's.
        let id = made["id"].as_str().unwrap();
        let (status, fixed) = app
            .request(
                Method::PATCH,
                &format!("/api/time/{id}"),
                Some(json!({"note": "reviewed"})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{fixed}");
        assert_eq!(fixed["agent"], "Claude");
        assert_eq!(report["agent_ms"], 20 * 60_000);
        // Devices pull it as a field of the entry, and can't write it.
        let (_, pulled) = app.get("/api/sync/pull?since=0&limit=1000").await;
        assert!(
            pulled["changes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c["entity"] == "timeentry"
                    && c["field"] == "agent"
                    && c["value"] == "Claude"),
            "{pulled}"
        );
    }
}
