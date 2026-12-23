//! Which areas (`interests`) a topic (`projects`), task or note is in, and
//! which one is its main area. Every read goes by these rules:
//!
//! - A topic is in the area in its own `interest_id` and in each one an
//!   area item (`areaitems`) adds.
//! - A task or note in a live topic is in all of the topic's areas; its own
//!   `interest_id` then counts for nothing. One with no topic is in its own.
//!   Either way its own area items add more.
//! - The main area gives the color, and time counts there alone, so nothing
//!   is counted twice. It's the first one that isn't archived: the topic's
//!   (or the task's own) `interest_id`, then the rest in the areas' order.
//! - An archived area takes along only what's in no other area. Such a
//!   topic or task has an archived main area, since every one it has is.

use rusqlite::OptionalExtension;
use serde_json::{Value, json};

use crate::engine::{LocalWriter, area_item_id};
use crate::error::ApiError;
use crate::model::Entity;

/// Every area of the topic `p` (a table alias), as rows of (id, rank).
fn topic_rows(p: &str) -> String {
    format!(
        "SELECT {p}.interest_id AS id, 0 AS rank
         UNION ALL SELECT ax.interest_id, 1 FROM areaitems ax
         WHERE ax.project_id = {p}.id AND ax.deleted = 0"
    )
}

/// Every area of the task or note `t` (a table alias), as rows of (id, rank).
fn task_rows(t: &str) -> String {
    format!(
        "SELECT ap.interest_id AS id, 0 AS rank FROM projects ap
         WHERE ap.id = {t}.project_id AND ap.deleted = 0
         UNION ALL SELECT ax.interest_id, 1 FROM areaitems ax
         JOIN projects ap ON ap.id = ax.project_id AND ap.deleted = 0
         WHERE ax.project_id = {t}.project_id AND ax.deleted = 0
         UNION ALL SELECT {t}.interest_id, 0
         WHERE NOT EXISTS (SELECT 1 FROM projects ap
                           WHERE ap.id = {t}.project_id AND ap.deleted = 0)
         UNION ALL SELECT ay.interest_id, 2 FROM areaitems ay
         WHERE ay.task_id = {t}.id AND ay.deleted = 0"
    )
}

/// The first live area of `rows`, archived ones last; null with none.
fn main_of(rows: &str) -> String {
    format!(
        "(SELECT am.id FROM ({rows}) ar JOIN interests am ON am.id = ar.id AND am.deleted = 0
          ORDER BY am.state = 'archived', ar.rank, am.position, am.id LIMIT 1)"
    )
}

/// Every live area of `rows` as a JSON array of ids, the main one first.
fn all_of(rows: &str) -> String {
    format!(
        "(SELECT json_group_array(id) FROM
          (SELECT am.id FROM ({rows}) ar JOIN interests am ON am.id = ar.id AND am.deleted = 0
           GROUP BY am.id ORDER BY am.state = 'archived', min(ar.rank), am.position, am.id))"
    )
}

/// SQL for the ids of the topic `p`'s areas, as a JSON array, main first.
pub fn topic_all(p: &str) -> String {
    all_of(&topic_rows(p))
}

/// SQL for the ids of the task or note `t`'s areas, as a JSON array, main
/// first.
pub fn task_all(t: &str) -> String {
    all_of(&task_rows(t))
}

/// SQL for the id of the topic `p`'s main area, or null.
pub fn topic_main(p: &str) -> String {
    main_of(&topic_rows(p))
}

/// SQL for the id of the task or note `t`'s main area, or null.
pub fn task_main(t: &str) -> String {
    main_of(&task_rows(t))
}

/// SQL that is true when the topic `p` is in the area `area` (a numbered SQL
/// parameter; it's read more than once).
pub fn topic_in(p: &str, area: &str) -> String {
    topic_where(p, &format!("= {area}"))
}

/// [`topic_in`] for any of several areas: `areas` is a numbered SQL
/// parameter with a JSON array of their ids.
pub fn topic_in_any(p: &str, areas: &str) -> String {
    topic_where(p, &format!("IN (SELECT value FROM json_each({areas}))"))
}

fn topic_where(p: &str, area: &str) -> String {
    format!(
        "{p}.id IN (
            SELECT bp.id FROM projects bp WHERE bp.interest_id {area}
            UNION ALL SELECT bx.project_id FROM areaitems bx
            WHERE bx.interest_id {area} AND bx.deleted = 0 AND bx.project_id IS NOT NULL)"
    )
}

/// SQL that is true when the task or note `t` is in the area `area` (a
/// numbered SQL parameter; it's read more than once). It starts from the
/// area, so SQLite works the list out once, from indexes.
pub fn task_in(t: &str, area: &str) -> String {
    task_where(t, &format!("= {area}"))
}

/// [`task_in`] for any of several areas: `areas` is a numbered SQL parameter
/// with a JSON array of their ids.
pub fn task_in_any(t: &str, areas: &str) -> String {
    task_where(t, &format!("IN (SELECT value FROM json_each({areas}))"))
}

fn task_where(t: &str, area: &str) -> String {
    format!(
        "{t}.id IN (
            SELECT bt.id FROM projects bp JOIN tasks bt ON bt.project_id = bp.id
            WHERE bp.deleted = 0 AND {topic}
            UNION ALL SELECT bt.id FROM tasks bt
            WHERE bt.interest_id {area}
              AND NOT EXISTS (SELECT 1 FROM projects bp
                              WHERE bp.id = bt.project_id AND bp.deleted = 0)
            UNION ALL SELECT bx.task_id FROM areaitems bx
            WHERE bx.interest_id {area} AND bx.deleted = 0 AND bx.task_id IS NOT NULL)",
        topic = topic_where("bp", area)
    )
}

/// SQL that is true when the task or note `t` was put in the area `area` (a
/// numbered SQL parameter; it's read more than once) itself, not only
/// through its topic.
pub fn task_own(t: &str, area: &str) -> String {
    format!(
        "(({t}.interest_id = {area} AND {t}.project_id IS NULL)
          OR {t}.id IN (SELECT bx.task_id FROM areaitems bx
                        WHERE bx.interest_id = {area} AND bx.deleted = 0))"
    )
}

/// SQL that is true when the task or note `t` sits in nothing yet: no topic
/// and no area.
pub fn task_loose(t: &str) -> String {
    format!(
        "({t}.project_id IS NULL AND {t}.interest_id IS NULL
          AND NOT EXISTS (SELECT 1 FROM areaitems bx WHERE bx.task_id = {t}.id AND bx.deleted = 0))"
    )
}

/// SQL that is true when an archived area takes the row along: it has one,
/// and every area it's in is archived. `main` is [`topic_main`] or
/// [`task_main`].
pub fn with_archived(main: &str) -> String {
    format!("EXISTS (SELECT 1 FROM interests aa WHERE aa.state = 'archived' AND aa.id = {main})")
}

/// An `areas` value from the API: area ids, the main one first, each once.
pub fn parse(value: &Value) -> Result<Vec<String>, ApiError> {
    let bad =
        || ApiError::BadRequest("areas must be a list of area ids, the main one first".into());
    let mut ids: Vec<String> = Vec::new();
    for v in value.as_array().ok_or_else(bad)? {
        let id = v.as_str().ok_or_else(bad)?;
        if !ids.iter().any(|i| i == id) {
            ids.push(id.to_owned());
        }
    }
    Ok(ids)
}

/// Puts the topic, task or note `id` in exactly `areas`, the main one
/// first, inside an open write. A task or note in a topic is in the topic's
/// areas whatever is said here, so only the others become its own.
pub fn set_in(
    w: &mut LocalWriter<'_>,
    entity: Entity,
    id: &str,
    areas: &[String],
) -> anyhow::Result<()> {
    for area in areas {
        let live: bool = w.tx().query_row(
            "SELECT EXISTS (SELECT 1 FROM interests WHERE id = ?1 AND deleted = 0)",
            [area],
            |r| r.get(0),
        )?;
        if !live {
            return Err(ApiError::BadRequest(format!("no area with id {area:?}")).into());
        }
    }
    let end = match entity {
        Entity::Project => "project_id",
        _ => "task_id",
    };
    let topic: Option<String> = match entity {
        Entity::Task => w
            .tx()
            .query_row(
                &format!(
                    "SELECT {} FROM tasks t JOIN projects p ON p.id = t.project_id AND p.deleted = 0
                     WHERE t.id = ?1",
                    topic_all("p")
                ),
                [id],
                |r| r.get(0),
            )
            .optional()?,
        _ => None,
    };
    let mut dropped: Vec<String> = Vec::new();
    let more: Vec<String> = match &topic {
        Some(theirs) => {
            let theirs: Vec<String> = serde_json::from_str(theirs)?;
            areas
                .iter()
                .filter(|a| !theirs.contains(a))
                .cloned()
                .collect()
        }
        None => {
            let main = areas.first();
            let now: Option<String> = w.tx().query_row(
                &format!("SELECT interest_id FROM {} WHERE id = ?1", entity.table()),
                [id],
                |r| r.get(0),
            )?;
            if now.as_ref() != main {
                w.set(entity, id, "interest_id", json!(main))?;
                dropped.extend(now);
            }
            areas.iter().skip(1).cloned().collect()
        }
    };
    let had: Vec<(String, String)> = w
        .tx()
        .prepare(&format!(
            "SELECT id, interest_id FROM areaitems
             WHERE {end} = ?1 AND deleted = 0 AND interest_id IS NOT NULL"
        ))?
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (item, area) in &had {
        if !more.contains(area) {
            w.set(Entity::AreaItem, item, "deleted", json!(true))?;
            dropped.push(area.clone());
        }
    }
    for area in more {
        if had.iter().any(|(_, a)| *a == area) {
            continue;
        }
        let item = area_item_id(id, &area);
        // One removed before comes back with the ends it had.
        let made: bool = w.tx().query_row(
            "SELECT EXISTS (SELECT 1 FROM areaitems WHERE id = ?1 AND interest_id IS NOT NULL)",
            [&item],
            |r| r.get(0),
        )?;
        if !made {
            w.set(Entity::AreaItem, &item, "interest_id", json!(area))?;
            w.set(Entity::AreaItem, &item, end, json!(id))?;
        }
        w.set(Entity::AreaItem, &item, "deleted", json!(false))?;
    }
    // Out of an area, a task comes off its canvas; its links stay.
    if entity == Entity::Task {
        for area in dropped.iter().filter(|a| !areas.contains(a)) {
            crate::canvas::unplace_in(w, &crate::engine::canvas_id(area), id)?;
        }
    }
    Ok(())
}

/// A topic can't be without an area. Only the API checks this, not sync, so
/// a device that was offline is never turned away; such a topic waits to be
/// sorted in the app.
pub fn needs_area(c: &rusqlite::Connection, topic: &str) -> anyhow::Result<()> {
    let has: bool = c.query_row(
        &format!(
            "SELECT {} IS NOT NULL FROM projects p WHERE p.id = ?1",
            topic_main("p")
        ),
        [topic],
        |r| r.get(0),
    )?;
    if !has {
        return Err(ApiError::BadRequest(
            "a topic needs at least one area: send areas, a list of areas".into(),
        )
        .into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::engine::{Author, area_item_id};
    use crate::model::Entity;
    use crate::testutil::TestApp;
    use axum::http::Method;
    use serde_json::{Value, json};

    /// Home, Garden and Trips; a topic Shed in Home and Garden; and tasks:
    /// `shed` in it, `both` in it and in Trips, `own` in Home and Trips with
    /// no topic, `far` in Trips through an area item alone, `loose` nowhere.
    async fn seed() -> TestApp {
        let app = TestApp::new().await;
        app.engine
            .write(Author::server(), |w| {
                let mut set = |e: Entity, id: &str, fields: Value| -> anyhow::Result<()> {
                    for (f, v) in fields.as_object().unwrap() {
                        w.set(e, id, f, v.clone())?;
                    }
                    Ok(())
                };
                set(Entity::Interest, "p", json!({"name": "Personal"}))?;
                for (id, at) in [("home", "a"), ("garden", "b"), ("trips", "c")] {
                    set(
                        Entity::Interest,
                        id,
                        json!({"name": id, "state": "active", "position": at}),
                    )?;
                }
                set(
                    Entity::Project,
                    "shed",
                    json!({"name": "Shed", "interest_id": "home", "status": "active"}),
                )?;
                for (id, fields) in [
                    ("t-shed", json!({"project_id": "shed"})),
                    ("t-both", json!({"project_id": "shed"})),
                    ("t-own", json!({"interest_id": "home"})),
                    ("t-far", json!({"description": ""})),
                    ("t-loose", json!({"description": ""})),
                ] {
                    set(Entity::Task, id, fields)?;
                    set(Entity::Task, id, json!({"title": id, "status": "todo"}))?;
                }
                for (end, item, area) in [
                    ("project_id", "shed", "garden"),
                    ("task_id", "t-both", "trips"),
                    ("task_id", "t-own", "trips"),
                    ("task_id", "t-far", "trips"),
                    // Said twice: the topic has it already.
                    ("task_id", "t-shed", "garden"),
                ] {
                    set(
                        Entity::AreaItem,
                        &area_item_id(item, area),
                        json!({"interest_id": area, end: item}),
                    )?;
                }
                Ok(())
            })
            .await
            .unwrap();
        app
    }

    async fn ids(app: &TestApp, query: &str) -> Vec<String> {
        let (_, out) = app.get(&format!("/api/tasks?{query}")).await;
        let mut ids: Vec<String> = out["tasks"]
            .as_array()
            .unwrap_or_else(|| panic!("{out}"))
            .iter()
            .map(|t| t["id"].as_str().unwrap().to_owned())
            .collect();
        ids.sort();
        ids
    }

    /// The row's areas, main first, as the shared SQL lists them.
    async fn areas(app: &TestApp, table: &'static str, id: &'static str) -> Vec<String> {
        app.engine
            .db
            .call(move |c| {
                let (all, main) = match table {
                    "projects" => (super::topic_all("x"), super::topic_main("x")),
                    _ => (super::task_all("x"), super::task_main("x")),
                };
                let (all, main): (String, Option<String>) = c.query_row(
                    &format!("SELECT {all}, {main} FROM {table} x WHERE x.id = ?1"),
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )?;
                let all: Vec<String> = serde_json::from_str(&all)?;
                assert_eq!(all.first(), main.as_ref(), "{id}: the main area leads");
                Ok(all)
            })
            .await
            .unwrap()
    }

    async fn state(app: &TestApp, area: &str, state: &str) {
        let (s, out) = app
            .request(
                Method::PATCH,
                &format!("/api/interests/{area}"),
                Some(json!({"state": state})),
            )
            .await;
        assert!(s.is_success(), "{out}");
    }

    #[tokio::test]
    async fn work_shows_in_each_of_its_areas() {
        let app = seed().await;
        assert_eq!(areas(&app, "projects", "shed").await, ["home", "garden"]);
        assert_eq!(areas(&app, "tasks", "t-shed").await, ["home", "garden"]);
        assert_eq!(
            areas(&app, "tasks", "t-both").await,
            ["home", "garden", "trips"]
        );
        assert_eq!(areas(&app, "tasks", "t-own").await, ["home", "trips"]);
        assert_eq!(areas(&app, "tasks", "t-far").await, ["trips"]);
        assert!(areas(&app, "tasks", "t-loose").await.is_empty());

        assert_eq!(
            ids(&app, "interest=home").await,
            ["t-both", "t-own", "t-shed"]
        );
        assert_eq!(ids(&app, "interest=garden").await, ["t-both", "t-shed"]);
        assert_eq!(
            ids(&app, "interest=trips").await,
            ["t-both", "t-far", "t-own"]
        );
        assert_eq!(ids(&app, "inbox=true").await, ["t-loose"]);
        assert_eq!(ids(&app, "").await.len(), 5, "each task once");

        let (_, garden) = app.get("/api/interests/garden").await;
        assert_eq!(garden["counts"]["open_tasks"], 2);
        assert_eq!(garden["counts"]["projects"], 1);
        let (_, found) = app.get("/api/search?q=shed&interest=garden").await;
        let kinds: Vec<&Value> = found["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| &r["kind"])
            .collect();
        assert!(kinds.contains(&&json!("project")), "{found}");
        assert!(kinds.contains(&&json!("task")), "{found}");
    }

    #[tokio::test]
    async fn time_counts_in_the_main_area_alone() {
        let app = seed().await;
        let now = crate::timer::now_ms();
        for id in ["t-both", "t-own", "t-far"] {
            let (s, out) = app
                .post(
                    &format!("/api/tasks/{id}/time"),
                    json!({"started_at": now - 600_000, "ended_at": now}),
                )
                .await;
            assert!(s.is_success(), "{out}");
        }
        let total = async |area: &str| {
            let (_, a) = app.get(&format!("/api/interests/{area}")).await;
            a["time"]["total_ms"].as_i64().unwrap()
        };
        assert_eq!(total("home").await, 1_200_000);
        assert_eq!(total("garden").await, 0);
        assert_eq!(total("trips").await, 600_000);
    }

    #[tokio::test]
    async fn an_archived_area_takes_only_what_is_in_no_other() {
        let app = seed().await;
        state(&app, "trips", "archived").await;
        assert_eq!(
            ids(&app, "").await,
            ["t-both", "t-loose", "t-own", "t-shed"],
            "t-far was in Trips alone"
        );
        state(&app, "home", "archived").await;
        // Shed lives on in Garden, which is its main area now.
        assert_eq!(areas(&app, "projects", "shed").await, ["garden", "home"]);
        assert_eq!(ids(&app, "").await, ["t-both", "t-loose", "t-shed"]);
        let (_, topics) = app.get("/api/projects").await;
        assert_eq!(topics["projects"].as_array().unwrap().len(), 1);
        state(&app, "garden", "archived").await;
        assert_eq!(ids(&app, "").await, ["t-loose"]);
        let (_, topics) = app.get("/api/projects").await;
        assert_eq!(topics["projects"], json!([]));
        // Trips back: what's in it is back, though its topic stays archived.
        state(&app, "trips", "active").await;
        assert_eq!(ids(&app, "").await, ["t-both", "t-far", "t-loose", "t-own"]);
        // Bringing the rest back puts everything where it was.
        state(&app, "home", "active").await;
        state(&app, "garden", "active").await;
        assert_eq!(areas(&app, "projects", "shed").await, ["home", "garden"]);
        assert_eq!(ids(&app, "").await.len(), 5);
    }

    #[tokio::test]
    async fn deleting_an_area_leaves_what_is_in_another() {
        let app = seed().await;
        app.request(Method::DELETE, "/api/interests/home", None)
            .await;
        assert_eq!(areas(&app, "projects", "shed").await, ["garden"]);
        assert_eq!(areas(&app, "tasks", "t-own").await, ["trips"]);
        assert_eq!(ids(&app, "").await.len(), 5, "nothing is deleted");
    }
}
