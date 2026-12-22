//! Purging a space: removing it and everything in it for good, change log
//! included, so nothing of it is left to sync or to restore.
//!
//! The ids that went are kept in `purged_ids`, so a device that was offline
//! can't bring them back with its old changes, and interests' budgets drop
//! the space.
//!
//! Only a space that's already deleted can be purged. Deleting it in the web
//! app (or `slate space rm`) first tells every device to drop it; purging
//! then removes what the server still keeps. Run it with slate stopped, and
//! keep a backup of the database until you're sure.

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;

use crate::model::Entity;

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

/// Finds a deleted space by key or id. Refuses a live one, and a key that
/// more than one deleted space had.
pub fn find_deleted(c: &Connection, space: &str) -> anyhow::Result<(String, String)> {
    let mut stmt =
        c.prepare("SELECT id, key, deleted FROM spaces WHERE id = ?1 OR key = upper(?1)")?;
    let rows = stmt
        .query_map([space], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)? != 0,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    if let Some((id, key, _)) = rows.iter().find(|(id, _, _)| id == space) {
        return match rows.iter().any(|(i, _, deleted)| i == id && *deleted) {
            true => Ok((id.clone(), key.clone())),
            false => anyhow::bail!("{key} isn't deleted: delete it in the app first"),
        };
    }
    let deleted: Vec<_> = rows.iter().filter(|r| r.2).collect();
    match (deleted.as_slice(), rows.is_empty()) {
        (_, true) => anyhow::bail!("no space {space:?}"),
        ([], false) => anyhow::bail!(
            "{} isn't deleted: delete it in the app (or `slate space rm`) first, so your devices drop it too",
            space.to_uppercase()
        ),
        ([one], _) => Ok((one.0.clone(), one.1.clone())),
        (many, _) => anyhow::bail!(
            "more than one deleted space was {}; give its id: {}",
            space.to_uppercase(),
            many.iter()
                .map(|r| r.0.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// Removes the deleted space `id` and everything in it. With `dry_run`,
/// counts what would go and changes nothing.
pub fn purge_space(c: &mut Connection, id: &str, dry_run: bool) -> anyhow::Result<Purged> {
    let deleted: Option<i64> = c
        .query_row("SELECT deleted FROM spaces WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .optional()?;
    match deleted {
        None => anyhow::bail!("no space {id:?}"),
        Some(0) => anyhow::bail!("that space isn't deleted: delete it in the app first"),
        Some(_) => {}
    }
    let tx = c.transaction()?;
    // Everything that goes, by entity, as in the change log.
    tx.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS purge (entity TEXT NOT NULL, id TEXT NOT NULL);
         DELETE FROM purge;",
    )?;
    let fill = [
        ("task", "SELECT id FROM tasks WHERE space_id = ?1"),
        ("project", "SELECT id FROM projects WHERE space_id = ?1"),
        ("label", "SELECT id FROM labels WHERE space_id = ?1"),
        ("habit", "SELECT id FROM habits WHERE space_id = ?1"),
        (
            "checkin",
            "SELECT id FROM checkins WHERE habit_id IN (SELECT id FROM habits WHERE space_id = ?1)",
        ),
        (
            "checkitem",
            "SELECT id FROM checkitems WHERE task_id IN (SELECT id FROM tasks WHERE space_id = ?1)",
        ),
        (
            "timeentry",
            "SELECT id FROM timeentries WHERE task_id IN (SELECT id FROM tasks WHERE space_id = ?1)",
        ),
        (
            "link",
            "SELECT id FROM links WHERE from_id IN (SELECT id FROM tasks WHERE space_id = ?1)
             OR to_id IN (SELECT id FROM tasks WHERE space_id = ?1)",
        ),
        (
            "canvas",
            "SELECT id FROM canvases WHERE project_id IN (SELECT id FROM projects WHERE space_id = ?1)",
        ),
        (
            "placement",
            "SELECT id FROM placements WHERE task_id IN (SELECT id FROM tasks WHERE space_id = ?1)
             OR canvas_id IN (SELECT id FROM canvases
                              WHERE project_id IN (SELECT id FROM projects WHERE space_id = ?1))",
        ),
        (
            "frame",
            "SELECT id FROM frames WHERE canvas_id IN (SELECT id FROM canvases
                WHERE project_id IN (SELECT id FROM projects WHERE space_id = ?1))",
        ),
        (
            "areaitem",
            "SELECT id FROM areaitems
             WHERE project_id IN (SELECT id FROM projects WHERE space_id = ?1)
             OR task_id IN (SELECT id FROM tasks WHERE space_id = ?1)",
        ),
        ("space", "SELECT id FROM spaces WHERE id = ?1"),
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
        ("space", "spaces"),
    ] {
        tx.execute(
            &format!("DELETE FROM {table} WHERE id IN (SELECT id FROM purge WHERE entity = ?1)"),
            [entity],
        )?;
    }
    tx.execute(
        "DELETE FROM task_former_ids WHERE space_id = ?1
         OR task_id IN (SELECT id FROM purge WHERE entity = 'task')",
        [id],
    )?;
    tx.execute(
        "DELETE FROM agent_changes WHERE task_id IN (SELECT id FROM purge WHERE entity = 'task')",
        [],
    )?;
    tx.execute("DELETE FROM task_counters WHERE space_id = ?1", [id])?;
    drop_from_budgets(&tx, id)?;
    tx.execute("DELETE FROM purge", [])?;
    tx.commit()?;
    // The removed rows are gone from the database pages too, not just
    // marked free, so a copy of the file doesn't still hold them.
    c.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); VACUUM;")?;
    Ok(out)
}

/// Takes the space out of every interest's budget, as slate's own change,
/// so devices drop it too.
fn drop_from_budgets(tx: &rusqlite::Transaction<'_>, space: &str) -> anyhow::Result<()> {
    let budgets: Vec<(String, String)> = tx
        .prepare("SELECT id, budget FROM interests WHERE budget IS NOT NULL")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let changed: Vec<(String, Value)> = budgets
        .into_iter()
        .filter_map(|(id, text)| {
            let mut budget: serde_json::Map<String, Value> = serde_json::from_str(&text).ok()?;
            budget.remove(space)?;
            let budget = match budget.is_empty() {
                true => Value::Null,
                false => Value::Object(budget),
            };
            Some((id, budget))
        })
        .collect();
    if changed.is_empty() {
        return Ok(());
    }
    crate::engine::write_in_migration(tx, |w| {
        for (id, budget) in changed {
            w.set(Entity::Interest, &id, "budget", budget)?;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use crate::testutil::TestApp;
    use axum::http::{Method, StatusCode};
    use serde_json::json;

    async fn setup() -> TestApp {
        let app = TestApp::new().await;
        for (path, body) in [
            (
                "/api/spaces",
                json!({"id": "w", "name": "Work", "key": "WRK"}),
            ),
            (
                "/api/spaces",
                json!({"id": "p", "name": "Personal", "key": "PER"}),
            ),
            ("/api/interests", json!({"id": "home", "name": "Home"})),
            (
                "/api/projects",
                json!({"id": "launch", "space_id": "w", "name": "Launch", "areas": ["home"]}),
            ),
            (
                "/api/labels",
                json!({"id": "ops", "space_id": "w", "name": "ops"}),
            ),
            (
                "/api/tasks",
                json!({"id": "t", "space_id": "w", "title": "Secret plan", "project_id": "launch", "labels": ["ops"]}),
            ),
            (
                "/api/tasks",
                json!({"id": "k", "space_id": "w", "title": "Secret step", "parent_id": "t"}),
            ),
            (
                "/api/tasks",
                json!({"id": "o", "space_id": "p", "title": "Call mom"}),
            ),
            (
                "/api/habits",
                json!({"id": "h", "space_id": "w", "name": "Standup"}),
            ),
            (
                "/api/interests",
                json!({"id": "rl", "name": "RL", "budget": {"w": 60, "p": 30}}),
            ),
            (
                "/api/interests",
                json!({"id": "cu", "name": "CUDA", "budget": {"w": 45}}),
            ),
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
        // Move a task out of Work and back, so a former id points at it.
        app.request(
            Method::PATCH,
            "/api/tasks/o",
            Some(json!({"space_id": "w"})),
        )
        .await;
        app.request(
            Method::PATCH,
            "/api/tasks/o",
            Some(json!({"space_id": "p"})),
        )
        .await;
        app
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
        assert!(err.to_string().contains("no space"), "{err}");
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
        let (status, _) = app.request(Method::DELETE, "/api/spaces/w", None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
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
        assert_eq!(dry.areaitems, 2);
        assert!(dry.changes > 0);
        assert_eq!(
            count(&app, "SELECT count(*) FROM tasks WHERE space_id = 'w'").await,
            2
        );
        assert_eq!(count(&app, "SELECT count(*) FROM purged_ids").await, 0);

        let done = app
            .engine
            .db
            .call(|c| super::purge_space(c, "w", false))
            .await
            .unwrap();
        assert_eq!(done, dry);
        for sql in [
            "SELECT count(*) FROM spaces WHERE id = 'w'",
            "SELECT count(*) FROM tasks WHERE space_id = 'w' OR id IN ('t', 'k')",
            "SELECT count(*) FROM projects WHERE space_id = 'w'",
            "SELECT count(*) FROM labels WHERE space_id = 'w'",
            "SELECT count(*) FROM habits WHERE space_id = 'w'",
            "SELECT count(*) FROM checkins WHERE habit_id = 'h'",
            "SELECT count(*) FROM checkitems WHERE task_id = 't'",
            "SELECT count(*) FROM timeentries WHERE task_id = 't'",
            "SELECT count(*) FROM links WHERE id = 'ln'",
            "SELECT count(*) FROM canvases WHERE id = 'canvas_launch'",
            "SELECT count(*) FROM placements WHERE id IN ('pl', 'po')",
            "SELECT count(*) FROM frames WHERE id = 'fr'",
            "SELECT count(*) FROM areaitems WHERE id IN ('ap', 'at')",
            "SELECT count(*) FROM task_former_ids WHERE space_id = 'w'",
            "SELECT count(*) FROM task_counters WHERE space_id = 'w'",
            "SELECT count(*) FROM agent_changes WHERE task_id != 'o'",
            "SELECT count(*) FROM changes WHERE value LIKE '%Secret%' OR entity_id IN ('w', 't', 'k', 'h', 'launch', 'ops', 'ln', 'canvas_launch', 'pl', 'po', 'fr', 'ap', 'at')",
        ] {
            assert_eq!(count(&app, sql).await, 0, "{sql}");
        }
        // Personal, its task and its time stay, change log and all.
        assert_eq!(
            count(
                &app,
                "SELECT count(*) FROM tasks WHERE id = 'o' AND space_id = 'p'"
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
        assert!(!pull.to_string().contains("WRK"), "{pull}");

        // Budgets drop Work, and devices hear of it.
        let (_, rl) = app.get("/api/interests/rl").await;
        assert_eq!(rl["budget"], json!({"p": 30}), "{rl}");
        let (_, cu) = app.get("/api/interests/cu").await;
        assert_eq!(cu["budget"], json!(null), "{cu}");
        assert_eq!(
            count(
                &app,
                "SELECT count(*) FROM changes WHERE entity = 'interest' AND field = 'budget'
                 AND client_id = 'server' AND entity_id != 'home'"
            )
            .await,
            2
        );
    }

    #[tokio::test]
    async fn a_device_that_missed_the_purge_cant_bring_it_back() {
        let app = setup().await;
        app.request(Method::DELETE, "/api/spaces/w", None).await;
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
                    {"entity": "space", "id": "w", "field": "deleted", "value": false, "hlc": hlc},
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
            "SELECT count(*) FROM spaces WHERE id = 'w'",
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
