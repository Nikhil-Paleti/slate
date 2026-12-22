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
    format!(
        "{p}.id IN (
            SELECT bp.id FROM projects bp WHERE bp.interest_id = {area}
            UNION ALL SELECT bx.project_id FROM areaitems bx
            WHERE bx.interest_id = {area} AND bx.deleted = 0 AND bx.project_id IS NOT NULL)"
    )
}

/// SQL that is true when the task or note `t` is in the area `area` (a
/// numbered SQL parameter; it's read more than once). It starts from the
/// area, so SQLite works the list out once, from indexes.
pub fn task_in(t: &str, area: &str) -> String {
    format!(
        "{t}.id IN (
            SELECT bt.id FROM projects bp JOIN tasks bt ON bt.project_id = bp.id
            WHERE bp.deleted = 0 AND {topic}
            UNION ALL SELECT bt.id FROM tasks bt
            WHERE bt.interest_id = {area}
              AND NOT EXISTS (SELECT 1 FROM projects bp
                              WHERE bp.id = bt.project_id AND bp.deleted = 0)
            UNION ALL SELECT bx.task_id FROM areaitems bx
            WHERE bx.interest_id = {area} AND bx.deleted = 0 AND bx.task_id IS NOT NULL)",
        topic = topic_in("bp", area)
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
                set(Entity::Space, "p", json!({"name": "Personal", "key": "PER"}))?;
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
                    json!({"space_id": "p", "name": "Shed", "interest_id": "home", "status": "active"}),
                )?;
                for (id, fields) in [
                    ("t-shed", json!({"space_id": "p", "project_id": "shed"})),
                    ("t-both", json!({"space_id": "p", "project_id": "shed"})),
                    ("t-own", json!({"space_id": "p", "interest_id": "home"})),
                    ("t-far", json!({"space_id": "p"})),
                    ("t-loose", json!({"space_id": "p"})),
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
        assert_eq!(garden["spaces"], json!(["PER"]));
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
