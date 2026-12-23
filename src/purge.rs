//! Purging an area: removing it and everything deleted in it for good, change
//! log included, so nothing of it is left to sync or to restore. What was in
//! it and lives on elsewhere stays.
//!
//! The ids that went are kept in `purged_ids`, so a device that was offline
//! can't bring them back with its old changes.
//!
//! Only one that's already deleted can be purged. Deleting it in the web
//! app (or `slate space rm`) first tells every device to drop it; purging
//! then removes what the server still keeps. Run it with slate stopped, and
//! keep a backup of the database until you're sure.

use rusqlite::{Connection, OptionalExtension, params};

/// How many rows of each kind a purge removes.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Purged {
    pub tasks: usize,
    pub projects: usize,
    pub labels: usize,
    pub habits: usize,
    pub checkins: usize,
    pub checkitems: usize,
    pub timeentries: usize,
    pub links: usize,
    pub canvases: usize,
    pub placements: usize,
    pub frames: usize,
    pub areaitems: usize,
    pub changes: usize,
}

impl std::fmt::Display for Purged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} tasks, {} projects, {} labels, {} habits, {} check-ins, {} checklist items, \
             {} time entries, {} links, {} canvases, {} placements, {} frames, {} further areas, \
             {} change-log rows",
            self.tasks,
            self.projects,
            self.labels,
            self.habits,
            self.checkins,
            self.checkitems,
            self.timeentries,
            self.links,
            self.canvases,
            self.placements,
            self.frames,
            self.areaitems,
            self.changes
        )
    }
}

/// Finds a deleted area by its id, its name, or the key it had as a space
/// (WRK). Refuses a live one, and a name more than one deleted area had.
pub fn find_deleted(c: &Connection, given: &str) -> anyhow::Result<(String, String)> {
    let rows = c
        .prepare(
            "SELECT i.id, i.name, i.deleted FROM interests i
             WHERE i.id = ?1 OR lower(trim(i.name)) = lower(trim(?1))
                OR i.id IN (SELECT space_id FROM retired_spaces WHERE key = upper(trim(?1)))
             ORDER BY i.id = ?1 DESC, i.created_at",
        )?
        .query_map([given], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, bool>(2)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let by_id = rows.first().filter(|r| r.0 == given);
    let fits: Vec<_> = match by_id {
        Some(r) => vec![r],
        None => rows.iter().filter(|r| r.2).collect(),
    };
    match (fits.as_slice(), rows.first()) {
        ([(id, name, true)], _) => Ok((id.clone(), name.clone())),
        (_, None) => anyhow::bail!("no deleted space {given:?}"),
        ([], Some((_, name, _))) | ([(_, name, _)], _) => anyhow::bail!(
            "{name} isn't deleted: delete it in the app (or `slate space rm`) first, so your devices drop it too"
        ),
        (many, _) => anyhow::bail!(
            "more than one deleted space was {given:?}; give its id: {}",
            many.iter()
                .map(|r| r.0.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// Removes the deleted area `id` and everything deleted in it. With
/// `dry_run`, counts what would go and changes nothing.
pub fn purge_space(c: &mut Connection, id: &str, dry_run: bool) -> anyhow::Result<Purged> {
    let deleted: Option<bool> = c
        .query_row("SELECT deleted FROM interests WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .optional()?;
    match deleted {
        None => anyhow::bail!("no space {id:?}"),
        Some(false) => anyhow::bail!("that space isn't deleted: delete it in the app first"),
        Some(true) => {}
    }
    let tx = c.transaction()?;
    // Everything that goes, by entity, as in the change log.
    tx.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS purge (entity TEXT NOT NULL, id TEXT NOT NULL);
         DELETE FROM purge;",
    )?;
    // In order: a later one can go by what an earlier one took.
    let fill = [
        ("interest", "SELECT id FROM interests WHERE id = ?1"),
        (
            "project",
            "SELECT id FROM projects WHERE deleted = 1 AND (interest_id = ?1 OR id IN (
                 SELECT project_id FROM areaitems WHERE interest_id = ?1 AND deleted = 0))",
        ),
        (
            "task",
            "SELECT id FROM tasks WHERE deleted = 1 AND (interest_id = ?1
                 OR id IN (SELECT task_id FROM areaitems WHERE interest_id = ?1 AND deleted = 0)
                 OR project_id IN (SELECT id FROM purge WHERE entity = 'project'))",
        ),
        // Their subtasks, which may be in no area themselves.
        (
            "task",
            "SELECT id FROM tasks WHERE deleted = 1 AND ?1 IS NOT NULL
               AND parent_id IN (SELECT id FROM purge WHERE entity = 'task')
               AND id NOT IN (SELECT id FROM purge WHERE entity = 'task')",
        ),
        (
            "habit",
            "SELECT id FROM habits WHERE deleted = 1 AND interest_id = ?1",
        ),
        // Labels belong to everyone; one that's deleted goes once no task
        // that stays has it.
        (
            "label",
            "SELECT id FROM labels WHERE deleted = 1 AND ?1 IS NOT NULL AND NOT EXISTS (
                 SELECT 1 FROM tasks t, json_each(t.labels) j WHERE j.value = labels.id
                   AND t.id NOT IN (SELECT id FROM purge WHERE entity = 'task'))",
        ),
        (
            "checkin",
            "SELECT id FROM checkins WHERE ?1 IS NOT NULL
               AND habit_id IN (SELECT id FROM purge WHERE entity = 'habit')",
        ),
        (
            "checkitem",
            "SELECT id FROM checkitems WHERE ?1 IS NOT NULL
               AND task_id IN (SELECT id FROM purge WHERE entity = 'task')",
        ),
        (
            "timeentry",
            "SELECT id FROM timeentries WHERE ?1 IS NOT NULL
               AND task_id IN (SELECT id FROM purge WHERE entity = 'task')",
        ),
        (
            "link",
            "SELECT id FROM links WHERE ?1 IS NOT NULL
               AND (from_id IN (SELECT id FROM purge WHERE entity = 'task')
                    OR to_id IN (SELECT id FROM purge WHERE entity = 'task'))",
        ),
        (
            "canvas",
            "SELECT id FROM canvases WHERE interest_id = ?1
                OR project_id IN (SELECT id FROM purge WHERE entity = 'project')",
        ),
        (
            "placement",
            "SELECT id FROM placements WHERE ?1 IS NOT NULL
               AND (task_id IN (SELECT id FROM purge WHERE entity = 'task')
                    OR canvas_id IN (SELECT id FROM purge WHERE entity = 'canvas'))",
        ),
        (
            "frame",
            "SELECT id FROM frames WHERE ?1 IS NOT NULL
               AND canvas_id IN (SELECT id FROM purge WHERE entity = 'canvas')",
        ),
        (
            "areaitem",
            "SELECT id FROM areaitems WHERE interest_id = ?1
                OR project_id IN (SELECT id FROM purge WHERE entity = 'project')
                OR task_id IN (SELECT id FROM purge WHERE entity = 'task')",
        ),
    ];
    for (entity, select) in fill {
        tx.execute(
            &format!(
                "INSERT INTO purge (entity, id) {}",
                select.replacen("SELECT id", "SELECT ?2, id", 1)
            ),
            params![id, entity],
        )?;
    }
    let count = |entity: &str| -> rusqlite::Result<usize> {
        tx.query_row(
            "SELECT count(*) FROM purge WHERE entity = ?1",
            [entity],
            |r| r.get::<_, i64>(0).map(|n| n as usize),
        )
    };
    let mut out = Purged {
        tasks: count("task")?,
        projects: count("project")?,
        labels: count("label")?,
        habits: count("habit")?,
        checkins: count("checkin")?,
        checkitems: count("checkitem")?,
        timeentries: count("timeentry")?,
        links: count("link")?,
        canvases: count("canvas")?,
        placements: count("placement")?,
        frames: count("frame")?,
        areaitems: count("areaitem")?,
        changes: 0,
    };
    out.changes = tx.query_row(
        "SELECT count(*) FROM changes ch WHERE EXISTS (SELECT 1 FROM purge p WHERE p.entity = ch.entity AND p.id = ch.entity_id)",
        [],
        |r| r.get::<_, i64>(0).map(|n| n as usize),
    )?;
    if dry_run {
        tx.rollback()?;
        return Ok(out);
    }
    tx.execute(
        "DELETE FROM changes WHERE EXISTS (SELECT 1 FROM purge p
         WHERE p.entity = changes.entity AND p.id = changes.entity_id)",
        [],
    )?;
    tx.execute(
        "INSERT OR IGNORE INTO purged_ids (entity, id) SELECT entity, id FROM purge",
        [],
    )?;
    for (entity, table) in [
        ("checkin", "checkins"),
        ("checkitem", "checkitems"),
        ("timeentry", "timeentries"),
        ("link", "links"),
        ("placement", "placements"),
        ("frame", "frames"),
        ("areaitem", "areaitems"),
        ("canvas", "canvases"),
        ("task", "tasks"),
        ("project", "projects"),
        ("label", "labels"),
        ("habit", "habits"),
        ("interest", "interests"),
    ] {
        tx.execute(
            &format!("DELETE FROM {table} WHERE id IN (SELECT id FROM purge WHERE entity = ?1)"),
            [entity],
        )?;
    }
    tx.execute(
        "DELETE FROM old_ids WHERE task_id IN (SELECT id FROM purge WHERE entity = 'task')",
        [],
    )?;
    tx.execute(
        "DELETE FROM agent_changes WHERE task_id IN (SELECT id FROM purge WHERE entity = 'task')",
        [],
    )?;
    tx.execute("DELETE FROM retired_spaces WHERE space_id = ?1", [id])?;
    tx.execute(
        "DELETE FROM label_aliases WHERE old_id IN (SELECT id FROM purge WHERE entity = 'label')
            OR label_id IN (SELECT id FROM purge WHERE entity = 'label')",
        [],
    )?;
    tx.execute("DELETE FROM purge", [])?;
    tx.commit()?;
    // The removed rows are gone from the database pages too, not just
    // marked free, so a copy of the file doesn't still hold them.
    c.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); VACUUM;")?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use crate::testutil::TestApp;
    use axum::http::{Method, StatusCode};
    use serde_json::json;

    async fn setup() -> TestApp {
        let app = TestApp::new().await;
        for (path, body) in [
            ("/api/interests", json!({"id": "w", "name": "Work"})),
            ("/api/interests", json!({"id": "p", "name": "Personal"})),
            (
                "/api/projects",
                json!({"id": "launch", "name": "Launch", "areas": ["w"]}),
            ),
            ("/api/labels", json!({"id": "ops", "name": "ops"})),
            (
                "/api/tasks",
                json!({"id": "t", "title": "Secret plan", "project_id": "launch", "labels": ["ops"]}),
            ),
            (
                "/api/tasks",
                json!({"id": "k", "title": "Secret step", "parent_id": "t"}),
            ),
            (
                "/api/tasks",
                json!({"id": "o", "title": "Call mom", "areas": ["p", "w"]}),
            ),
            (
                "/api/habits",
                json!({"id": "h", "name": "Standup", "interest_id": "w"}),
            ),
            ("/api/interests", json!({"id": "rl", "name": "RL"})),
            ("/api/interests", json!({"id": "cu", "name": "CUDA"})),
            ("/api/tasks/t/checklist", json!({"text": "Secret item"})),
            (
                "/api/tasks/t/time",
                json!({"started_at": 1_765_000_000_000_i64, "ended_at": 1_765_000_060_000_i64}),
            ),
            (
                "/api/tasks/o/time",
                json!({"started_at": 1_765_000_000_000_i64, "ended_at": 1_765_000_060_000_i64}),
            ),
        ] {
            let (status, out) = app.post(path, body).await;
            assert!(status.is_success(), "{path}: {out}");
        }
        let (status, _) = app
            .request(
                Method::PUT,
                "/api/habits/h/checkins/2026-12-01",
                Some(json!({"count": 1})),
            )
            .await;
        assert!(status.is_success());
        // A link from Work to Personal goes with Work.
        app.engine
            .write(crate::engine::Author::server(), |w| {
                w.set(crate::model::Entity::Link, "ln", "from_id", json!("t"))?;
                w.set(crate::model::Entity::Link, "ln", "to_id", json!("o"))?;
                // Work's topic and task in one more area each, Personal's too.
                for (id, end, item) in [
                    ("ap", "project_id", "launch"),
                    ("at", "task_id", "t"),
                    ("ao", "task_id", "o"),
                ] {
                    let e = crate::model::Entity::AreaItem;
                    w.set(e, id, "interest_id", json!("rl"))?;
                    w.set(e, id, end, json!(item))?;
                }
                w.set(
                    crate::model::Entity::Canvas,
                    "canvas_launch",
                    "project_id",
                    json!("launch"),
                )?;
                w.set(
                    crate::model::Entity::Placement,
                    "pl",
                    "canvas_id",
                    json!("canvas_launch"),
                )?;
                w.set(crate::model::Entity::Placement, "pl", "task_id", json!("t"))?;
                w.set(
                    crate::model::Entity::Placement,
                    "po",
                    "canvas_id",
                    json!("canvas_launch"),
                )?;
                w.set(crate::model::Entity::Placement, "po", "task_id", json!("o"))?;
                w.set(
                    crate::model::Entity::Frame,
                    "fr",
                    "canvas_id",
                    json!("canvas_launch"),
                )
            })
            .await
            .unwrap();
        // It was an old space, with a merged label of its own.
        app.engine
            .db
            .call(|c| {
                c.execute_batch(
                    "INSERT INTO retired_spaces (id, key, name, space_id) VALUES ('ow', 'WRK', 'Work', 'w');
                     INSERT INTO label_aliases (old_id, label_id) VALUES ('ops2', 'ops');
                     INSERT INTO old_ids (old_id, task_id) VALUES ('WRK-1', 't'), ('PER-1', 'o');",
                )?;
                Ok(())
            })
            .await
            .unwrap();
        app
    }

    /// Deletes Work with everything that's only in it.
    async fn delete_work(app: &TestApp) {
        for at in [
            "tasks/k",
            "tasks/t",
            "projects/launch",
            "habits/h",
            "labels/ops",
            "interests/w",
        ] {
            let (status, _) = app
                .request(Method::DELETE, &format!("/api/{at}"), None)
                .await;
            assert_eq!(status, StatusCode::NO_CONTENT, "{at}");
        }
    }

    async fn count(app: &TestApp, sql: &'static str) -> i64 {
        app.engine
            .db
            .call(move |c| Ok(c.query_row(sql, [], |r| r.get(0))?))
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn refuses_a_space_that_isnt_deleted() {
        let app = setup().await;
        let err = app
            .engine
            .db
            .call(|c| super::find_deleted(c, "wrk"))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("isn't deleted"), "{err}");
        let err = app
            .engine
            .db
            .call(|c| super::purge_space(c, "w", false))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("isn't deleted"), "{err}");
        let err = app
            .engine
            .db
            .call(|c| super::find_deleted(c, "NOPE"))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("no deleted space"), "{err}");
    }

    #[tokio::test]
    async fn purges_a_deleted_space_and_its_history_and_nothing_else() {
        let app = setup().await;
        app.engine
            .db
            .call(|c| {
                c.execute_batch(
                    "INSERT INTO agent_changes (task_id, field, old, agent, hlc, at)
                     VALUES ('t', 'title', '\"Secret old plan\"', 'claude', 'x', 1),
                            ('o', 'title', '\"Call mum\"', 'claude', 'x', 1);",
                )?;
                Ok(())
            })
            .await
            .unwrap();
        delete_work(&app).await;
        let others = count(
            &app,
            "SELECT count(*) FROM changes WHERE entity_id IN ('p', 'o')",
        )
        .await;

        // A dry run counts and changes nothing.
        let dry = app
            .engine
            .db
            .call(|c| {
                let (id, _) = super::find_deleted(c, "wrk")?;
                super::purge_space(c, &id, true)
            })
            .await
            .unwrap();
        assert_eq!(
            (dry.tasks, dry.projects, dry.labels, dry.habits),
            (2, 1, 1, 1)
        );
        assert_eq!((dry.checkins, dry.checkitems, dry.timeentries), (1, 1, 1));
        assert_eq!(
            (dry.links, dry.canvases, dry.placements, dry.frames),
            (1, 1, 2, 1)
        );
        assert_eq!(dry.areaitems, 3, "with the other task's place in it");
        assert!(dry.changes > 0);
        assert_eq!(count(&app, "SELECT count(*) FROM tasks").await, 3);
        assert_eq!(count(&app, "SELECT count(*) FROM purged_ids").await, 0);

        let done = app
            .engine
            .db
            .call(|c| super::purge_space(c, "w", false))
            .await
            .unwrap();
        assert_eq!(done, dry);
        for sql in [
            "SELECT count(*) FROM interests WHERE id = 'w'",
            "SELECT count(*) FROM tasks WHERE id IN ('t', 'k')",
            "SELECT count(*) FROM projects",
            "SELECT count(*) FROM labels",
            "SELECT count(*) FROM habits",
            "SELECT count(*) FROM retired_spaces",
            "SELECT count(*) FROM label_aliases",
            "SELECT count(*) FROM checkins WHERE habit_id = 'h'",
            "SELECT count(*) FROM checkitems WHERE task_id = 't'",
            "SELECT count(*) FROM timeentries WHERE task_id = 't'",
            "SELECT count(*) FROM links WHERE id = 'ln'",
            "SELECT count(*) FROM canvases WHERE id = 'canvas_launch'",
            "SELECT count(*) FROM placements WHERE id IN ('pl', 'po')",
            "SELECT count(*) FROM frames WHERE id = 'fr'",
            "SELECT count(*) FROM areaitems WHERE id IN ('ap', 'at') OR interest_id = 'w'",
            "SELECT count(*) FROM old_ids WHERE task_id != 'o'",
            "SELECT count(*) FROM agent_changes WHERE task_id != 'o'",
            "SELECT count(*) FROM changes WHERE value LIKE '%Secret%' OR entity_id IN ('w', 't', 'k', 'h', 'launch', 'ops', 'ln', 'canvas_launch', 'pl', 'po', 'fr', 'ap', 'at')",
        ] {
            assert_eq!(count(&app, sql).await, 0, "{sql}");
        }
        // Personal, its task and its time stay, change log and all.
        assert_eq!(
            count(
                &app,
                "SELECT count(*) FROM tasks WHERE id = 'o' AND interest_id = 'p' AND deleted = 0"
            )
            .await,
            1
        );
        assert_eq!(
            count(&app, "SELECT count(*) FROM timeentries WHERE task_id = 'o'").await,
            1
        );
        assert_eq!(
            count(
                &app,
                "SELECT count(*) FROM changes WHERE entity_id IN ('p', 'o')"
            )
            .await,
            others
        );
        assert_eq!(count(&app, "SELECT count(*) FROM agent_changes").await, 1);
        // A full pull no longer mentions Work.
        let (_, pull) = app.get("/api/sync/pull?since=0").await;
        assert!(!pull.to_string().contains("Secret"), "{pull}");
        assert!(!pull.to_string().contains("Work"), "{pull}");
    }

    #[tokio::test]
    async fn a_device_that_missed_the_purge_cant_bring_it_back() {
        let app = setup().await;
        delete_work(&app).await;
        app.engine
            .db
            .call(|c| super::purge_space(c, "w", false))
            .await
            .unwrap();
        let hlc = crate::testutil::hlc_at(1, "phone");
        let (status, body) = app
            .post(
                "/api/sync/push",
                json!({"client_id": "phone", "changes": [
                    {"entity": "task", "id": "t", "field": "title", "value": "Secret plan", "hlc": hlc},
                    {"entity": "interest", "id": "w", "field": "deleted", "value": false, "hlc": hlc},
                    {"entity": "task", "id": "o", "field": "title", "value": "Call dad", "hlc": hlc},
                ]}),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let codes: Vec<_> = body["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["code"].as_str().unwrap_or("ok"))
            .collect();
        assert_eq!(codes, ["purged", "purged", "ok"]);
        for sql in [
            "SELECT count(*) FROM tasks WHERE id = 't'",
            "SELECT count(*) FROM interests WHERE id = 'w'",
            "SELECT count(*) FROM changes WHERE entity_id IN ('t', 'w')",
        ] {
            assert_eq!(count(&app, sql).await, 0, "{sql}");
        }
        // Both of Work's tasks are remembered.
        assert_eq!(
            count(
                &app,
                "SELECT count(*) FROM purged_ids WHERE entity = 'task'"
            )
            .await,
            2
        );
    }
}
