//! Time tracking, added by hand after the fact:
//! `POST /api/v2/tasks/{id}/time`, `PATCH`/`DELETE /api/v2/time/{id}`, and
//! `GET /api/v2/time?from=DATE&to=DATE` lists the time spent on those days:
//! `total_ms` counts each entry in full, and `clock_ms` counts overlapping
//! ones once.
//! `GET /api/v2/tasks/{id}` lists a task's entries as `time_entries`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Fields, create, not_found, remove, tasks};
use crate::auth::Caller;
use crate::engine::{Engine, LocalWriter};
use crate::error::{ApiError, ApiResult};
use crate::habits::{parse_date, server_today};
use crate::model::Entity;
use crate::timer;

pub fn routes() -> Router<Engine> {
    Router::new()
        .route("/api/v2/tasks/{id}/time", post(add))
        .route("/api/v2/time", get(report))
        .route("/api/v2/time/{id}", patch(edit).delete(delete))
}

async fn fetch(engine: &Engine, id: String) -> ApiResult<Value> {
    engine
        .db
        .call(move |c| Ok(timer::read(c, &id)?))
        .await?
        .ok_or_else(|| not_found(Entity::TimeEntry))
}

fn time_field(body: &Fields, field: &str) -> ApiResult<Option<i64>> {
    match body.get(field) {
        None => Ok(None),
        Some(v) => v.as_i64().map(Some).ok_or_else(|| {
            ApiError::BadRequest(format!("{field} must be a time in Unix milliseconds"))
        }),
    }
}

/// `POST /api/v2/tasks/{id}/time` with `started_at` and `ended_at`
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
            "started_at and ended_at are required".into(),
        ));
    };
    timer::check_span(started, Some(ended), timer::now_ms())?;
    // The end goes in before the start, as devices send them.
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

/// `PATCH /api/v2/time/{id}` with `started_at`, `ended_at`, `note` or
/// `task_id`. An entry always has an end.
async fn edit(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
    Json(mut body): Json<Fields>,
) -> ApiResult<Json<Value>> {
    if body.get("ended_at").is_some_and(Value::is_null) {
        return Err(ApiError::BadRequest("ended_at can't be cleared".into()));
    }
    if let Some(task) = body.get("task_id").and_then(Value::as_str) {
        let task = tasks::resolve(&engine, task.to_owned()).await?;
        body.insert("task_id".into(), json!(task));
    }
    time_field(&body, "started_at")?;
    time_field(&body, "ended_at")?;
    let key = id.clone();
    let found = engine
        .write(caller.author(), move |w| edit_in(w, &key, body))
        .await?;
    if !found {
        return Err(not_found(Entity::TimeEntry));
    }
    Ok(Json(fetch(&engine, id).await?))
}

/// Changes an entry inside an open write, if it's there: whether it was. Its
/// start and end, as they'd be after, are checked together.
pub(crate) fn edit_in(w: &mut LocalWriter<'_>, id: &str, body: Fields) -> anyhow::Result<bool> {
    let Some((was_started, was_ended)) = timer::span(w.tx(), id)? else {
        return Ok(false);
    };
    let to = |field: &str| body.get(field).and_then(Value::as_i64);
    let started = to("started_at").or(was_started).unwrap_or_default();
    timer::check_span(started, to("ended_at").or(was_ended), timer::now_ms())?;
    // Set the end before the start, as when adding.
    let mut fields: Vec<(String, Value)> = body.into_iter().collect();
    fields.sort_by_key(|(f, _)| f == "started_at");
    for (field, value) in fields {
        w.set(Entity::TimeEntry, id, &field, value)?;
    }
    Ok(true)
}

/// `DELETE /api/v2/time/{id}`.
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
    /// Only this task (by any id it has).
    task: Option<String>,
}

/// `GET /api/v2/time[?from=DATE][&to=DATE][&task=7k3m9x2q]`: entries that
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
        app.post("/api/v2/spaces", json!({"id": "p", "name": "Personal"}))
            .await;
        app.loose_topic("home", "Home").await;
        for (id, title, parent) in [
            ("a", "Paint", Value::Null),
            ("b", "Sand", json!("a")),
            ("c", "Taxes", Value::Null),
        ] {
            let (status, body) = app
                .post(
                    "/api/v2/tasks",
                    json!({"id": id, "title": title,
                           "parent_id": parent, "topic_id": "home"}),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{body}");
        }
        app
    }

    #[tokio::test]
    async fn a_status_never_adds_time() {
        let app = setup().await;
        for status in ["in_progress", "todo", "in_progress", "done"] {
            let (code, body) = app
                .request(
                    Method::PATCH,
                    "/api/v2/tasks/00000001",
                    Some(json!({ "status": status, "estimate": 30, "do_on": "2026-12-21" })),
                )
                .await;
            assert_eq!(code, StatusCode::OK, "{body}");
        }
        let (_, task) = app.get("/api/v2/tasks/00000001").await;
        assert_eq!(task["time_entries"], json!([]));
        assert_eq!(task["time"], json!({"own_ms": 0, "total_ms": 0}));
        let (status, _) = app.post("/api/v2/tasks/00000001/timer", json!({})).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "no timers");
    }

    #[tokio::test]
    async fn totals_add_up_to_parents_and_topics() {
        let app = setup().await;
        let now = now_ms();
        let add = |task: &'static str, hours: i64| {
            let app = &app;
            async move {
                let (status, body) = app
                    .post(
                        &format!("/api/v2/tasks/{task}/time"),
                        json!({"started_at": now - hours * HOUR - HOUR,
                               "ended_at": now - HOUR, "note": "by hand"}),
                    )
                    .await;
                assert_eq!(status, StatusCode::CREATED, "{body}");
                body
            }
        };
        let entry = add("00000001", 2).await;
        assert_eq!(entry["duration_ms"], 2 * HOUR);
        add("00000002", 1).await;
        add("00000003", 3).await;

        let (_, a) = app.get("/api/v2/tasks/00000001").await;
        assert_eq!(a["time"]["own_ms"], 2 * HOUR);
        assert_eq!(a["time"]["total_ms"], 3 * HOUR, "the subtask's hour counts");
        let (_, list) = app.get("/api/v2/tasks?parent=none&sort=created").await;
        assert_eq!(list["tasks"][0]["time"]["total_ms"], 3 * HOUR);
        let (_, home) = app.get("/api/v2/topics/home").await;
        assert_eq!(home["time_ms"], 6 * HOUR);

        // A deleted subtask's time drops out.
        app.request(Method::DELETE, "/api/v2/tasks/00000002", None)
            .await;
        let (_, a) = app.get("/api/v2/tasks/00000001").await;
        assert_eq!(a["time"]["total_ms"], 2 * HOUR);
    }

    #[tokio::test]
    async fn fix_and_delete_entries() {
        let app = setup().await;
        let now = now_ms();
        let (_, e) = app
            .post(
                "/api/v2/tasks/00000001/time",
                json!({"started_at": now - 2 * HOUR, "ended_at": now - HOUR}),
            )
            .await;
        let url = format!("/api/v2/time/{}", e["id"].as_str().unwrap());

        let (status, fixed) = app
            .request(
                Method::PATCH,
                &url,
                Some(
                    json!({"started_at": now - 3 * HOUR, "note": "longer", "task_id": "00000003"}),
                ),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{fixed}");
        assert_eq!(fixed["duration_ms"], 2 * HOUR);
        assert_eq!(fixed["task"], "00000003");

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
        let (_, c) = app.get("/api/v2/tasks/00000003").await;
        assert_eq!(c["time"]["own_ms"], 0);

        let (status, _) = app
            .post(
                "/api/v2/tasks/00000001/time",
                json!({"started_at": now - HOUR}),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "an end is needed");
        let (status, _) = app
            .post(
                "/api/v2/tasks/00000001/time",
                json!({"started_at": now, "ended_at": now - HOUR}),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn report_gives_clock_time_when_entries_overlap() {
        let app = setup().await;
        let now = now_ms();
        // Two hours on 00000001 and one on 00000002 inside them, both ended an
        // hour ago, so they fall in today or yesterday.
        for (task, from, to) in [("00000001", 3 * HOUR, HOUR), ("00000002", 2 * HOUR, HOUR)] {
            let (status, body) = app
                .post(
                    &format!("/api/v2/tasks/{task}/time"),
                    json!({"started_at": now - from, "ended_at": now - to}),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{body}");
        }
        let today = crate::habits::server_today();
        let (_, r) = app
            .get(&format!(
                "/api/v2/time?from={}&to={today}",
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
            "/api/v2/tasks/00000001/time",
            json!({"started_at": start - HOUR, "ended_at": start + HOUR}),
        )
        .await;
        let (status, _) = app.get("/api/v2/time?from=2020-01-01&to=2026-01-01").await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "years at once are refused");
        let (status, r) = app.get(&format!("/api/v2/time?from={yesterday}")).await;
        assert_eq!(status, StatusCode::OK, "{r}");
        assert_eq!(r["from"], yesterday.to_string());
        assert_eq!(r["to"], yesterday.to_string());
        assert_eq!(r["entries"].as_array().unwrap().len(), 1);
        assert_eq!(r["entries"][0]["duration_ms"], 2 * HOUR);
        assert_eq!(r["entries"][0]["in_range_ms"], HOUR);
        assert_eq!(r["total_ms"], HOUR);

        let (_, both) = app
            .get(&format!(
                "/api/v2/time?from={before}&to={yesterday}&task=00000001"
            ))
            .await;
        assert_eq!(both["total_ms"], 2 * HOUR);
        let (_, other) = app
            .get(&format!(
                "/api/v2/time?from={before}&to={today}&task=00000003"
            ))
            .await;
        assert_eq!(other["entries"], json!([]));
        let (_, empty_today) = app.get("/api/v2/time").await;
        assert_eq!(empty_today["from"], today.to_string());
        let (status, _) = app
            .get(&format!("/api/v2/time?from={today}&to={yesterday}"))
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
                "/api/v2/tasks/a/time",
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
                            "params": {"name": "log_time", "arguments": {"id": "00000001", "minutes": 20}}})),
                &token("Claude"),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{r}");
        // From yesterday: just after 4 AM, when the day turns, some of the
        // 20 minutes are the day before's.
        let today = crate::habits::server_today();
        let (_, report) = app
            .get(&format!(
                "/api/v2/time?from={}&to={today}",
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
                &format!("/api/v2/time/{id}"),
                Some(json!({"note": "reviewed"})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{fixed}");
        assert_eq!(fixed["agent"], "Claude");
        assert_eq!(report["agent_ms"], 20 * 60_000);
        // Devices pull it as a field of the entry, and can't write it.
        let (_, pulled) = app.get("/api/v2/sync/pull?since=0&limit=1000").await;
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
