//! Notes on projects and interests. They're added through their parent
//! (`POST /api/projects/{id}/notes`, `POST /api/interests/{id}/notes`) and
//! changed by their own id; `GET` on the parent lists them as `notes`.
//! `POST /api/notes/{id}/task` turns one into a task.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{patch, post};
use axum::{Json, Router};
use serde_json::{Value, json};

use super::{Fields, create, insert_in, not_found, prepare, remove, update};
use crate::auth::Caller;
use crate::engine::{Engine, LocalWriter};
use crate::error::{ApiError, ApiResult};
use crate::model::Entity;
use crate::notes::{self, Parent};

pub fn routes() -> Router<Engine> {
    Router::new()
        .route("/api/projects/{id}/notes", post(add_to_project))
        .route("/api/interests/{id}/notes", post(add_to_interest))
        .route("/api/notes/{id}", patch(edit).delete(delete))
        .route("/api/notes/{id}/task", post(make_task))
}

async fn fetch(engine: &Engine, id: String) -> ApiResult<Json<Value>> {
    engine
        .db
        .call(move |c| Ok(notes::read(c, &id)?))
        .await?
        .map(Json)
        .ok_or_else(|| not_found(Entity::Note))
}

/// `POST /api/projects/{id}/notes` with `text`, and optionally `url`,
/// `done`, `pinned` and `position`. Goes at the end unless a position is
/// given.
async fn add_to_project(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
    Json(body): Json<Fields>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    add(engine, caller, Parent::Project, id, body).await
}

/// `POST /api/interests/{id}/notes`, as for a project.
async fn add_to_interest(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
    Json(body): Json<Fields>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    add(engine, caller, Parent::Interest, id, body).await
}

async fn add(
    engine: Engine,
    caller: Caller,
    parent: Parent,
    id: String,
    mut body: Fields,
) -> ApiResult<(StatusCode, Json<Value>)> {
    if body.contains_key("project_id") || body.contains_key("interest_id") {
        return Err(ApiError::BadRequest(
            "a note's project or interest comes from the address".into(),
        ));
    }
    let (live, at_end) = {
        let id = id.clone();
        engine
            .db
            .call(move |c| {
                let live = match parent {
                    Parent::Project => super::projects::read(c, &id)?.is_some(),
                    Parent::Interest => crate::interests::read(c, &id)?.is_some(),
                };
                Ok((live, notes::next_position(c, parent, &id)?))
            })
            .await?
    };
    if !live {
        return Err(not_found(match parent {
            Parent::Project => Entity::Project,
            Parent::Interest => Entity::Interest,
        }));
    }
    body.insert(parent.column().into(), json!(id));
    let defaults = [
        ("url", json!("")),
        ("done", json!(false)),
        ("pinned", json!(false)),
        ("position", json!(at_end)),
        ("deleted", json!(false)),
    ];
    let id = create(
        &engine,
        caller.author(),
        Entity::Note,
        body,
        &defaults,
        &["text"],
    )
    .await?;
    Ok((StatusCode::CREATED, fetch(&engine, id).await?))
}

/// `PATCH /api/notes/{id}` with `text`, `url`, `done`, `pinned` or
/// `position`.
async fn edit(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
    Json(body): Json<Fields>,
) -> ApiResult<Json<Value>> {
    update(&engine, caller.author(), Entity::Note, id.clone(), body).await?;
    fetch(&engine, id).await
}

/// `DELETE /api/notes/{id}`.
async fn delete(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    remove(&engine, caller.author(), Entity::Note, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/notes/{id}/task`, optionally with `space_id` and the new
/// task's `id`. Makes a backlog task from the note (its text as the title,
/// its link as the description) and removes the note, in one write. A
/// project's note goes into the project; an interest's note is linked to
/// the interest, in the one space it reaches or the `space_id` given.
async fn make_task(
    State(engine): State<Engine>,
    caller: Caller,
    Path(id): Path<String>,
    Json(body): Json<Fields>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let task = engine
        .write(caller.author(), move |w| to_task_in(w, &id, body))
        .await?;
    let found = engine
        .db
        .call(move |c| Ok(super::tasks::read(c, &task)?))
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(found.ok_or_else(|| not_found(Entity::Task))?),
    ))
}

/// [`make_task`] inside an open write. Returns the new task's id.
pub fn to_task_in(
    w: &mut LocalWriter<'_>,
    note_id: &str,
    mut body: Fields,
) -> anyhow::Result<String> {
    let Some(note) = notes::read(w.tx(), note_id)? else {
        return Err(not_found(Entity::Note).into());
    };
    let wanted = match body.remove("space_id") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s),
        Some(_) => return Err(ApiError::BadRequest("space_id must be a space's id".into()).into()),
    };
    if let Some(extra) = body.keys().find(|k| *k != "id") {
        return Err(ApiError::BadRequest(format!("unexpected field {extra}")).into());
    }

    let mut task = Fields::new();
    if let Some(project) = note["project_id"].as_str() {
        let space: String = w.tx().query_row(
            "SELECT space_id FROM projects WHERE id = ?1",
            [project],
            |r| r.get(0),
        )?;
        if wanted.as_ref().is_some_and(|s| *s != space) {
            return Err(ApiError::BadRequest(
                "a project's note becomes a task in the project's space".into(),
            )
            .into());
        }
        task.insert("space_id".into(), json!(space));
        task.insert("project_id".into(), json!(project));
    } else if let Some(interest) = note["interest_id"].as_str() {
        let space = match wanted {
            Some(space) => space,
            None => {
                let mut spaces = crate::interests::space_ids(w.tx(), interest)?;
                if spaces.len() != 1 {
                    return Err(ApiError::BadRequest(
                        "this interest isn't in exactly one space yet; give space_id".into(),
                    )
                    .into());
                }
                spaces.remove(0)
            }
        };
        task.insert("space_id".into(), json!(space));
        task.insert("interest_id".into(), json!(interest));
    }
    if let Some(id) = body.remove("id") {
        task.insert("id".into(), id);
    }
    task.insert("title".into(), note["text"].clone());

    let defaults = [
        ("description", note["url"].clone()),
        ("status", json!("backlog")),
        ("priority", json!(0)),
        ("labels", json!([])),
        ("due", Value::Null),
        ("estimate", Value::Null),
        ("do_on", Value::Null),
        ("project_id", Value::Null),
        ("parent_id", Value::Null),
        ("position", json!("")),
        ("deleted", json!(false)),
    ];
    let (id, fields) = prepare(task, &defaults, &["space_id", "title"])?;
    insert_in(w, Entity::Task, &id, fields)?;
    w.set(Entity::Note, note_id, "deleted", json!(true))?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use crate::testutil::TestApp;
    use axum::http::{Method, StatusCode};
    use serde_json::json;

    async fn setup() -> TestApp {
        let app = TestApp::new().await;
        app.post(
            "/api/spaces",
            json!({"id": "p", "name": "Personal", "key": "PER"}),
        )
        .await;
        let (status, _) = app
            .post(
                "/api/projects",
                json!({"id": "house", "space_id": "p", "name": "House"}),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
        let (status, _) = app
            .post("/api/interests", json!({"id": "rl", "name": "RL"}))
            .await;
        assert_eq!(status, StatusCode::CREATED);
        app
    }

    #[tokio::test]
    async fn add_pin_tick_delete() {
        let app = setup().await;
        let (status, plan) = app
            .post(
                "/api/projects/house/notes",
                json!({"text": "Floor plan", "url": "https://example.com/plan"}),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{plan}");
        assert_eq!(plan["project_id"], "house");
        assert_eq!(plan["interest_id"], json!(null));
        assert_eq!(plan["pinned"], false);
        let (_, paint) = app
            .post("/api/projects/house/notes", json!({"text": "Pick paint"}))
            .await;
        assert_eq!(paint["url"], "");
        assert!(plan["position"].as_str() < paint["position"].as_str());

        let paint_url = format!("/api/notes/{}", paint["id"].as_str().unwrap());
        let (status, paint) = app
            .request(Method::PATCH, &paint_url, Some(json!({"pinned": true})))
            .await;
        assert_eq!(status, StatusCode::OK, "{paint}");

        let (_, house) = app.get("/api/projects/house").await;
        let texts: Vec<_> = house["note_list"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["text"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(texts, ["Pick paint", "Floor plan"]);
        let (_, list) = app.get("/api/projects").await;
        assert!(
            list["projects"][0].get("note_list").is_none(),
            "lists stay short"
        );

        let (status, _) = app.request(Method::DELETE, &paint_url, None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, _) = app
            .request(Method::PATCH, &paint_url, Some(json!({"done": true})))
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (_, house) = app.get("/api/projects/house").await;
        assert_eq!(house["note_list"].as_array().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn interests_have_notes_too() {
        let app = setup().await;
        let (status, note) = app
            .post("/api/interests/rl/notes", json!({"text": "Read Sutton"}))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{note}");
        assert_eq!(note["interest_id"], "rl");
        app.request(
            Method::PATCH,
            "/api/interests/rl",
            Some(json!({"notes": "Why I care"})),
        )
        .await;
        let (_, rl) = app.get("/api/interests/rl").await;
        assert_eq!(rl["note_list"][0]["text"], "Read Sutton");
        assert_eq!(rl["notes"], "Why I care", "the interest's own text stays");

        let url = format!("/api/notes/{}", note["id"].as_str().unwrap());
        let (status, body) = app
            .request(Method::PATCH, &url, Some(json!({"project_id": "house"})))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(body["error"]["code"], "note_parent");
    }

    #[tokio::test]
    async fn a_project_note_becomes_a_task_in_the_project() {
        let app = setup().await;
        let (_, note) = app
            .post(
                "/api/projects/house/notes",
                json!({"text": "Fix the gate", "url": "https://example.com/gate"}),
            )
            .await;
        let url = format!("/api/notes/{}/task", note["id"].as_str().unwrap());
        let (status, task) = app.post(&url, json!({})).await;
        assert_eq!(status, StatusCode::CREATED, "{task}");
        assert_eq!(task["title"], "Fix the gate");
        assert_eq!(task["description"], "https://example.com/gate");
        assert_eq!(task["project_id"], "house");
        assert_eq!(task["space_id"], "p");
        assert_eq!(task["status"], "backlog");
        assert_eq!(task["identifier"], "PER-1");

        let (_, house) = app.get("/api/projects/house").await;
        assert_eq!(house["note_list"], json!([]));
        let (status, _) = app.post(&url, json!({})).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "a note becomes one task");
    }

    #[tokio::test]
    async fn an_interest_note_needs_one_space() {
        let app = setup().await;
        let (_, note) = app
            .post("/api/interests/rl/notes", json!({"text": "Read Sutton"}))
            .await;
        let url = format!("/api/notes/{}/task", note["id"].as_str().unwrap());
        let (status, body) = app.post(&url, json!({})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "no space yet: {body}");

        // Once the interest reaches one space, that's where it goes.
        app.request(
            Method::PATCH,
            "/api/projects/house",
            Some(json!({"interest_id": "rl"})),
        )
        .await;
        let (status, task) = app.post(&url, json!({"id": "sutton"})).await;
        assert_eq!(status, StatusCode::CREATED, "{task}");
        assert_eq!(task["id"], "sutton");
        assert_eq!(task["space_id"], "p");
        assert_eq!(task["interest_id"], "rl");
        assert_eq!(task["project_id"], json!(null));

        // In two spaces, it has to be told which.
        app.post(
            "/api/spaces",
            json!({"id": "w", "name": "Side", "key": "SID"}),
        )
        .await;
        app.post(
            "/api/projects",
            json!({"id": "gym", "space_id": "w", "name": "Gym", "interest_id": "rl"}),
        )
        .await;
        let (_, note) = app
            .post("/api/interests/rl/notes", json!({"text": "Try PPO"}))
            .await;
        let url = format!("/api/notes/{}/task", note["id"].as_str().unwrap());
        let (status, _) = app.post(&url, json!({})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, _) = app.post(&url, json!({"title": "x"})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, task) = app.post(&url, json!({"space_id": "w"})).await;
        assert_eq!(status, StatusCode::CREATED, "{task}");
        assert_eq!(task["identifier"], "SID-1");
    }

    #[tokio::test]
    async fn needs_text_a_live_parent_and_a_good_link() {
        let app = setup().await;
        let (status, _) = app.post("/api/projects/house/notes", json!({})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, _) = app
            .post("/api/projects/nope/notes", json!({"text": "x"}))
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _) = app
            .post(
                "/api/projects/house/notes",
                json!({"text": "x", "interest_id": "rl"}),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, body) = app
            .post(
                "/api/projects/house/notes",
                json!({"text": "x", "url": "javascript:alert(1)"}),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "invalid_value");

        let (status, _) = app
            .request(Method::DELETE, "/api/projects/house", None)
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, _) = app
            .post("/api/projects/house/notes", json!({"text": "x"}))
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
}
