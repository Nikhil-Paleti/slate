//! Which spaces (`spaces`) a topic (`topics`), task or note is in, and
//! which one is its main space. Every read goes by these rules:
//!
//! - A topic is in the space in its own `space_id` and in each one a
//!   space item (`spaceitems`) adds.
//! - A task or note in a live topic is in all of the topic's spaces; its own
//!   `space_id` then counts for nothing. One with no topic is in its own.
//!   Either way its own space items add more.
//! - The main space gives the color, and time counts there alone, so nothing
//!   is counted twice. It's the first one that isn't archived: the topic's
//!   (or the task's own) `space_id`, then the rest in the spaces' order.
//! - An archived space takes along only what's in no other space. Such a
//!   topic or task has an archived main space, since every one it has is.

use rusqlite::OptionalExtension;
use serde_json::{Value, json};

use crate::engine::{LocalWriter, space_item_id};
use crate::error::ApiError;
use crate::model::Entity;

/// Every space of the topic `p` (a table alias), as rows of (id, rank).
fn topic_rows(p: &str) -> String {
    format!(
        "SELECT {p}.space_id AS id, 0 AS rank
         UNION ALL SELECT ax.space_id, 1 FROM spaceitems ax
         WHERE ax.topic_id = {p}.id AND ax.deleted = 0"
    )
}

/// Every space of the task or note `t` (a table alias), as rows of (id, rank).
fn task_rows(t: &str) -> String {
    format!(
        "SELECT ap.space_id AS id, 0 AS rank FROM topics ap
         WHERE ap.id = {t}.topic_id AND ap.deleted = 0
         UNION ALL SELECT ax.space_id, 1 FROM spaceitems ax
         JOIN topics ap ON ap.id = ax.topic_id AND ap.deleted = 0
         WHERE ax.topic_id = {t}.topic_id AND ax.deleted = 0
         UNION ALL SELECT {t}.space_id, 0
         WHERE NOT EXISTS (SELECT 1 FROM topics ap
                           WHERE ap.id = {t}.topic_id AND ap.deleted = 0)
         UNION ALL SELECT ay.space_id, 2 FROM spaceitems ay
         WHERE ay.task_id = {t}.id AND ay.deleted = 0"
    )
}

/// The first live space of `rows`, archived ones last; null with none.
fn main_of(rows: &str) -> String {
    format!(
        "(SELECT am.id FROM ({rows}) ar JOIN spaces am ON am.id = ar.id AND am.deleted = 0
          ORDER BY am.state = 'archived', ar.rank, am.position, am.id LIMIT 1)"
    )
}

/// Every live space of `rows` as a JSON array of ids, the main one first.
fn all_of(rows: &str) -> String {
    format!(
        "(SELECT json_group_array(id) FROM
          (SELECT am.id FROM ({rows}) ar JOIN spaces am ON am.id = ar.id AND am.deleted = 0
           GROUP BY am.id ORDER BY am.state = 'archived', min(ar.rank), am.position, am.id))"
    )
}

/// SQL for the ids of the topic `p`'s spaces, as a JSON array, main first.
pub fn topic_all(p: &str) -> String {
    all_of(&topic_rows(p))
}

/// SQL for the ids of the task or note `t`'s spaces, as a JSON array, main
/// first.
pub fn task_all(t: &str) -> String {
    all_of(&task_rows(t))
}

/// The ids of the spaces the task or note `id` was put in itself, not
/// through its topic, main first.
pub fn own(c: &rusqlite::Connection, id: &str) -> rusqlite::Result<Vec<String>> {
    let rows = format!(
        "SELECT t.space_id AS id, 0 AS rank WHERE {}
         UNION ALL SELECT ay.space_id, 2 FROM spaceitems ay
         WHERE ay.task_id = t.id AND ay.deleted = 0",
        no_topic("t")
    );
    let list: String = c.query_row(
        &format!("SELECT {} FROM tasks t WHERE t.id = ?1", all_of(&rows)),
        [id],
        |r| r.get(0),
    )?;
    Ok(serde_json::from_str(&list).unwrap_or_default())
}

/// SQL for the id of the topic `p`'s main space, or null.
pub fn topic_main(p: &str) -> String {
    main_of(&topic_rows(p))
}

/// SQL for the id of the task or note `t`'s main space, or null.
pub fn task_main(t: &str) -> String {
    main_of(&task_rows(t))
}

/// SQL that is true when the topic `p` is in the space `space` (a numbered SQL
/// parameter; it's read more than once).
pub fn topic_in(p: &str, space: &str) -> String {
    topic_where(p, &format!("= {space}"))
}

/// [`topic_in`] for any of several spaces: `spaces` is a numbered SQL
/// parameter with a JSON array of their ids.
pub fn topic_in_any(p: &str, spaces: &str) -> String {
    topic_where(p, &format!("IN (SELECT value FROM json_each({spaces}))"))
}

fn topic_where(p: &str, space: &str) -> String {
    format!(
        "{p}.id IN (
            SELECT bp.id FROM topics bp WHERE bp.space_id {space}
            UNION ALL SELECT bx.topic_id FROM spaceitems bx
            WHERE bx.space_id {space} AND bx.deleted = 0 AND bx.topic_id IS NOT NULL)"
    )
}

/// SQL that is true when the task or note `t` is in the space `space` (a
/// numbered SQL parameter; it's read more than once). It starts from the
/// space, so SQLite works the list out once, from indexes.
pub fn task_in(t: &str, space: &str) -> String {
    task_where(t, &format!("= {space}"))
}

/// [`task_in`] for any of several spaces: `spaces` is a numbered SQL parameter
/// with a JSON array of their ids.
pub fn task_in_any(t: &str, spaces: &str) -> String {
    task_where(t, &format!("IN (SELECT value FROM json_each({spaces}))"))
}

fn task_where(t: &str, space: &str) -> String {
    format!(
        "{t}.id IN (
            SELECT bt.id FROM topics bp JOIN tasks bt ON bt.topic_id = bp.id
            WHERE bp.deleted = 0 AND {topic}
            UNION ALL SELECT bt.id FROM tasks bt
            WHERE bt.space_id {space}
              AND NOT EXISTS (SELECT 1 FROM topics bp
                              WHERE bp.id = bt.topic_id AND bp.deleted = 0)
            UNION ALL SELECT bx.task_id FROM spaceitems bx
            WHERE bx.space_id {space} AND bx.deleted = 0 AND bx.task_id IS NOT NULL)",
        topic = topic_where("bp", space)
    )
}

/// SQL that is true when the task or note `t` is in no topic. A deleted one
/// doesn't count.
fn no_topic(t: &str) -> String {
    format!("NOT EXISTS (SELECT 1 FROM topics bt WHERE bt.id = {t}.topic_id AND bt.deleted = 0)")
}

/// SQL that is true when the task or note `t` was put in the space `space` (a
/// numbered SQL parameter; it's read more than once) itself, not only
/// through its topic.
pub fn task_own(t: &str, space: &str) -> String {
    let none = no_topic(t);
    format!(
        "(({t}.space_id = {space} AND {none})
          OR {t}.id IN (SELECT bx.task_id FROM spaceitems bx
                        WHERE bx.space_id = {space} AND bx.deleted = 0))"
    )
}

/// SQL that is true when the task or note `t` sits in nothing yet: no topic
/// and no space.
pub fn task_loose(t: &str) -> String {
    let none = no_topic(t);
    format!(
        "({none} AND {t}.space_id IS NULL
          AND NOT EXISTS (SELECT 1 FROM spaceitems bx WHERE bx.task_id = {t}.id AND bx.deleted = 0))"
    )
}

/// SQL that is true when an archived space takes the row along: it has one,
/// and every space it's in is archived. `main` is [`topic_main`] or
/// [`task_main`].
pub fn with_archived(main: &str) -> String {
    format!("EXISTS (SELECT 1 FROM spaces aa WHERE aa.state = 'archived' AND aa.id = {main})")
}

/// A `spaces` value from the API: space ids, the main one first, each once.
pub fn parse(value: &Value) -> Result<Vec<String>, ApiError> {
    let bad =
        || ApiError::BadRequest("spaces must be a list of space ids, the main one first".into());
    let mut ids: Vec<String> = Vec::new();
    for v in value.as_array().ok_or_else(bad)? {
        let id = v.as_str().ok_or_else(bad)?;
        if !ids.iter().any(|i| i == id) {
            ids.push(id.to_owned());
        }
    }
    Ok(ids)
}

/// Puts the topic, task or note `id` in exactly `spaces`, the main one
/// first, inside an open write. A task or note in a topic is in the topic's
/// spaces whatever is said here, so only the others become its own.
pub fn set_in(
    w: &mut LocalWriter<'_>,
    entity: Entity,
    id: &str,
    spaces: &[String],
) -> anyhow::Result<()> {
    for space in spaces {
        let live: bool = w.tx().query_row(
            "SELECT EXISTS (SELECT 1 FROM spaces WHERE id = ?1 AND deleted = 0)",
            [space],
            |r| r.get(0),
        )?;
        if !live {
            return Err(ApiError::BadRequest(format!("no space with id {space:?}")).into());
        }
    }
    let end = match entity {
        Entity::Topic => "topic_id",
        _ => "task_id",
    };
    let topic: Option<String> = match entity {
        Entity::Task => w
            .tx()
            .query_row(
                &format!(
                    "SELECT {} FROM tasks t JOIN topics p ON p.id = t.topic_id AND p.deleted = 0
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
            spaces
                .iter()
                .filter(|a| !theirs.contains(a))
                .cloned()
                .collect()
        }
        None => {
            let main = spaces.first();
            let now: Option<String> = w.tx().query_row(
                &format!("SELECT space_id FROM {} WHERE id = ?1", entity.table()),
                [id],
                |r| r.get(0),
            )?;
            if now.as_ref() != main {
                w.set(entity, id, "space_id", json!(main))?;
                dropped.extend(now);
            }
            spaces.iter().skip(1).cloned().collect()
        }
    };
    let had: Vec<(String, String)> = w
        .tx()
        .prepare(&format!(
            "SELECT id, space_id FROM spaceitems
             WHERE {end} = ?1 AND deleted = 0 AND space_id IS NOT NULL"
        ))?
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (item, space) in &had {
        if !more.contains(space) {
            w.set(Entity::SpaceItem, item, "deleted", json!(true))?;
            dropped.push(space.clone());
        }
    }
    for space in more {
        if had.iter().any(|(_, a)| *a == space) {
            continue;
        }
        let item = space_item_id(id, &space);
        // One removed before comes back with the ends it had.
        let made: bool = w.tx().query_row(
            "SELECT EXISTS (SELECT 1 FROM spaceitems WHERE id = ?1 AND space_id IS NOT NULL)",
            [&item],
            |r| r.get(0),
        )?;
        if !made {
            w.set(Entity::SpaceItem, &item, "space_id", json!(space))?;
            w.set(Entity::SpaceItem, &item, end, json!(id))?;
        }
        w.set(Entity::SpaceItem, &item, "deleted", json!(false))?;
    }
    // Out of a space, a task comes off its canvas; its links stay.
    if entity == Entity::Task {
        for space in dropped.iter().filter(|a| !spaces.contains(a)) {
            crate::canvas::unplace_in(w, &crate::engine::canvas_id(space), id)?;
        }
    }
    Ok(())
}

/// A topic can't be without a space. Only the API checks this, not sync, so
/// a device that was offline is never turned away; such a topic waits to be
/// sorted in the app.
pub fn needs_space(c: &rusqlite::Connection, topic: &str) -> anyhow::Result<()> {
    let has: bool = c.query_row(
        &format!(
            "SELECT {} IS NOT NULL FROM topics p WHERE p.id = ?1",
            topic_main("p")
        ),
        [topic],
        |r| r.get(0),
    )?;
    if !has {
        return Err(ApiError::BadRequest(
            "a topic needs at least one space: send spaces, a list of spaces".into(),
        )
        .into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::engine::{Author, space_item_id};
    use crate::model::Entity;
    use crate::testutil::TestApp;
    use axum::http::Method;
    use serde_json::{Value, json};

    /// Home, Garden and Trips; a topic Shed in Home and Garden; and tasks:
    /// `shed` in it, `both` in it and in Trips, `own` in Home and Trips with
    /// no topic, `far` in Trips through a space item alone, `loose` nowhere.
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
                set(Entity::Space, "p", json!({"name": "Personal"}))?;
                for (id, at) in [("home", "a"), ("garden", "b"), ("trips", "c")] {
                    set(
                        Entity::Space,
                        id,
                        json!({"name": id, "state": "active", "position": at}),
                    )?;
                }
                set(
                    Entity::Topic,
                    "shed",
                    json!({"name": "Shed", "space_id": "home", "status": "active"}),
                )?;
                for (id, fields) in [
                    ("t-shed", json!({"topic_id": "shed"})),
                    ("t-both", json!({"topic_id": "shed"})),
                    ("t-own", json!({"space_id": "home"})),
                    ("t-far", json!({"description": ""})),
                    ("t-loose", json!({"description": ""})),
                ] {
                    set(Entity::Task, id, fields)?;
                    set(Entity::Task, id, json!({"title": id, "status": "todo"}))?;
                }
                for (end, item, space) in [
                    ("topic_id", "shed", "garden"),
                    ("task_id", "t-both", "trips"),
                    ("task_id", "t-own", "trips"),
                    ("task_id", "t-far", "trips"),
                    // Said twice: the topic has it already.
                    ("task_id", "t-shed", "garden"),
                ] {
                    set(
                        Entity::SpaceItem,
                        &space_item_id(item, space),
                        json!({"space_id": space, end: item}),
                    )?;
                }
                Ok(())
            })
            .await
            .unwrap();
        app
    }

    async fn ids(app: &TestApp, query: &str) -> Vec<String> {
        let (_, out) = app.get(&format!("/api/v2/tasks?{query}")).await;
        let mut ids: Vec<String> = out["tasks"]
            .as_array()
            .unwrap_or_else(|| panic!("{out}"))
            .iter()
            .map(|t| t["id"].as_str().unwrap().to_owned())
            .collect();
        ids.sort();
        ids
    }

    /// The row's spaces, main first, as the shared SQL lists them.
    async fn spaces(app: &TestApp, table: &'static str, id: &'static str) -> Vec<String> {
        app.engine
            .db
            .call(move |c| {
                let (all, main) = match table {
                    "topics" => (super::topic_all("x"), super::topic_main("x")),
                    _ => (super::task_all("x"), super::task_main("x")),
                };
                let (all, main): (String, Option<String>) = c.query_row(
                    &format!("SELECT {all}, {main} FROM {table} x WHERE x.id = ?1"),
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )?;
                let all: Vec<String> = serde_json::from_str(&all)?;
                assert_eq!(all.first(), main.as_ref(), "{id}: the main space leads");
                Ok(all)
            })
            .await
            .unwrap()
    }

    async fn state(app: &TestApp, space: &str, state: &str) {
        let (s, out) = app
            .request(
                Method::PATCH,
                &format!("/api/v2/spaces/{space}"),
                Some(json!({"state": state})),
            )
            .await;
        assert!(s.is_success(), "{out}");
    }

    #[tokio::test]
    async fn work_shows_in_each_of_its_spaces() {
        let app = seed().await;
        assert_eq!(spaces(&app, "topics", "shed").await, ["home", "garden"]);
        assert_eq!(spaces(&app, "tasks", "t-shed").await, ["home", "garden"]);
        assert_eq!(
            spaces(&app, "tasks", "t-both").await,
            ["home", "garden", "trips"]
        );
        assert_eq!(spaces(&app, "tasks", "t-own").await, ["home", "trips"]);
        assert_eq!(spaces(&app, "tasks", "t-far").await, ["trips"]);
        assert!(spaces(&app, "tasks", "t-loose").await.is_empty());

        assert_eq!(ids(&app, "space=home").await, ["t-both", "t-own", "t-shed"]);
        assert_eq!(ids(&app, "space=garden").await, ["t-both", "t-shed"]);
        assert_eq!(ids(&app, "space=trips").await, ["t-both", "t-far", "t-own"]);
        assert_eq!(ids(&app, "no_space=true").await, ["t-loose"]);
        assert_eq!(ids(&app, "").await.len(), 5, "each task once");

        let (_, garden) = app.get("/api/v2/spaces/garden").await;
        assert_eq!(garden["counts"]["open_tasks"], 2);
        assert_eq!(garden["counts"]["topics"], 1);
        let (_, found) = app.get("/api/v2/search?q=shed&space=garden").await;
        let kinds: Vec<&Value> = found["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| &r["kind"])
            .collect();
        assert!(kinds.contains(&&json!("topic")), "{found}");
        assert!(kinds.contains(&&json!("task")), "{found}");
    }

    #[tokio::test]
    async fn time_counts_in_the_main_space_alone() {
        let app = seed().await;
        let now = crate::timer::now_ms();
        for id in ["t-both", "t-own", "t-far"] {
            let (s, out) = app
                .post(
                    &format!("/api/v2/tasks/{id}/time"),
                    json!({"started_at": now - 600_000, "ended_at": now}),
                )
                .await;
            assert!(s.is_success(), "{out}");
        }
        let total = async |space: &str| {
            let (_, a) = app.get(&format!("/api/v2/spaces/{space}")).await;
            a["time"]["total_ms"].as_i64().unwrap()
        };
        assert_eq!(total("home").await, 1_200_000);
        assert_eq!(total("garden").await, 0);
        assert_eq!(total("trips").await, 600_000);
    }

    #[tokio::test]
    async fn an_archived_space_takes_only_what_is_in_no_other() {
        let app = seed().await;
        state(&app, "trips", "archived").await;
        assert_eq!(
            ids(&app, "").await,
            ["t-both", "t-loose", "t-own", "t-shed"],
            "t-far was in Trips alone"
        );
        state(&app, "home", "archived").await;
        // Shed lives on in Garden, which is its main space now.
        assert_eq!(spaces(&app, "topics", "shed").await, ["garden", "home"]);
        assert_eq!(ids(&app, "").await, ["t-both", "t-loose", "t-shed"]);
        let (_, topics) = app.get("/api/v2/topics").await;
        assert_eq!(topics["topics"].as_array().unwrap().len(), 1);
        state(&app, "garden", "archived").await;
        assert_eq!(ids(&app, "").await, ["t-loose"]);
        let (_, topics) = app.get("/api/v2/topics").await;
        assert_eq!(topics["topics"], json!([]));
        // Trips back: what's in it is back, though its topic stays archived.
        state(&app, "trips", "active").await;
        assert_eq!(ids(&app, "").await, ["t-both", "t-far", "t-loose", "t-own"]);
        // Bringing the rest back puts everything where it was.
        state(&app, "home", "active").await;
        state(&app, "garden", "active").await;
        assert_eq!(spaces(&app, "topics", "shed").await, ["home", "garden"]);
        assert_eq!(ids(&app, "").await.len(), 5);
    }

    #[tokio::test]
    async fn deleting_a_space_leaves_what_is_in_another() {
        let app = seed().await;
        app.request(Method::DELETE, "/api/v2/spaces/home", None)
            .await;
        assert_eq!(spaces(&app, "topics", "shed").await, ["garden"]);
        assert_eq!(spaces(&app, "tasks", "t-own").await, ["trips"]);
        assert_eq!(ids(&app, "").await.len(), 5, "nothing is deleted");
    }
}
