//! What counts as archived. A task or note is archived when it is itself,
//! or its project is, or its parent task is (subtasks go with their
//! parent), or the interest it belongs to is. A project is archived when
//! it is itself or its interest is. Archived work drops out of everyday
//! lists but stays editable, searchable and counted.

/// SQL that is true when the task `t` (a table alias) is archived, by
/// itself or by its home.
pub fn task_sql(t: &str) -> String {
    format!(
        "({t}.archived_at IS NOT NULL
          OR EXISTS (SELECT 1 FROM projects ap
                     WHERE ap.id = {t}.project_id AND ap.archived_at IS NOT NULL)
          OR EXISTS (SELECT 1 FROM tasks at
                     LEFT JOIN projects atp ON atp.id = at.project_id
                     WHERE at.id = {t}.parent_id
                       AND (at.archived_at IS NOT NULL OR atp.archived_at IS NOT NULL))
          OR EXISTS (SELECT 1 FROM interests ai
                     WHERE ai.state = 'archived'
                       AND ai.id = coalesce((SELECT aip.interest_id FROM projects aip
                                             WHERE aip.id = {t}.project_id AND aip.deleted = 0),
                                            {t}.interest_id)))"
    )
}

/// SQL that is true when the project `p` (a table alias) is archived, by
/// itself or by its interest.
pub fn project_sql(p: &str) -> String {
    format!(
        "({p}.archived_at IS NOT NULL
          OR EXISTS (SELECT 1 FROM interests ai
                     WHERE ai.id = {p}.interest_id AND ai.state = 'archived'))"
    )
}

/// Which work a list shows: live (the default), archived only, or both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    Live,
    Archived,
    All,
}

impl Show {
    /// Reads `exclude` (the default), `only` or `include`.
    pub fn parse(s: Option<&str>) -> Result<Self, String> {
        match s.unwrap_or("exclude") {
            "exclude" => Ok(Show::Live),
            "only" => Ok(Show::Archived),
            "include" => Ok(Show::All),
            other => Err(format!(
                "unknown archived {other:?}; use exclude, only or include"
            )),
        }
    }

    /// The condition to add to a WHERE, given the "is archived" SQL.
    pub fn clause(self, archived: &str) -> String {
        match self {
            Show::Live => format!(" AND NOT {archived}"),
            Show::Archived => format!(" AND {archived}"),
            Show::All => String::new(),
        }
    }
}

/// How often the server looks for work to archive by itself.
pub const SWEEP_EVERY: std::time::Duration = std::time::Duration::from_secs(60 * 60);

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// Archives done and canceled work that has been closed longer than his
/// `archive_after_days`, as changes by slate he can see and undo. Does
/// nothing until that setting is set. Never touches open work, skips a
/// project that still has open tasks, and leaves alone anything that was
/// unarchived after it closed, until it closes again. Returns how many
/// tasks and projects it archived.
pub fn sweep(w: &mut crate::engine::LocalWriter<'_>, now_ms: i64) -> anyhow::Result<usize> {
    use crate::model::{Entity, SETTINGS_ID};
    use rusqlite::OptionalExtension;

    let days: Option<i64> = w
        .tx()
        .query_row(
            "SELECT archive_after_days FROM settings WHERE id = ?1 AND deleted = 0",
            [SETTINGS_ID],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    let Some(days) = days else { return Ok(0) };
    let cutoff = now_ms - days * DAY_MS;
    // An archived_at change since it closed means he set it, archive or
    // unarchive; either way it's his call until the work closes again.
    let untouched = |entity: &str, alias: &str| {
        format!(
            "NOT EXISTS (SELECT 1 FROM changes c
                         WHERE c.entity = '{entity}' AND c.entity_id = {alias}.id
                           AND c.field = 'archived_at'
                           AND CAST(substr(c.hlc, 1, 16) AS INTEGER) >= {alias}.closed_at)"
        )
    };
    let ids = |sql: &str| -> rusqlite::Result<Vec<String>> {
        w.tx()
            .prepare(sql)?
            .query_map([cutoff], |r| r.get(0))?
            .collect()
    };
    let tasks = ids(&format!(
        "SELECT t.id FROM tasks t
         WHERE t.deleted = 0 AND t.archived_at IS NULL
           AND t.status IN ('done', 'canceled') AND t.closed_at <= ?1 AND {}
         ORDER BY t.closed_at, t.id",
        untouched("task", "t")
    ))?;
    let projects = ids(&format!(
        "SELECT p.id FROM projects p
         WHERE p.deleted = 0 AND p.archived_at IS NULL
           AND p.status IN ('done', 'canceled') AND p.closed_at <= ?1 AND {}
           AND NOT EXISTS (SELECT 1 FROM tasks o
                           WHERE o.project_id = p.id AND o.deleted = 0 AND o.kind = 'task'
                             AND o.status NOT IN ('done', 'canceled'))
         ORDER BY p.closed_at, p.id",
        untouched("project", "p")
    ))?;
    for id in &tasks {
        w.set(Entity::Task, id, "archived_at", now_ms.into())?;
    }
    for id in &projects {
        w.set(Entity::Project, id, "archived_at", now_ms.into())?;
    }
    Ok(tasks.len() + projects.len())
}

/// Runs [`sweep`] now and then every [`SWEEP_EVERY`], until the server
/// shuts down.
pub async fn keep_sweeping(engine: crate::engine::Engine) {
    let mut closing = engine.closing();
    let mut every = tokio::time::interval(SWEEP_EVERY);
    loop {
        tokio::select! {
            _ = every.tick() => {}
            _ = closing.changed() => return,
        }
        let now = crate::hlc::wall_ms() as i64;
        match engine
            .write(crate::engine::Author::server(), move |w| sweep(w, now))
            .await
        {
            Ok(0) => {}
            Ok(n) => tracing::info!(archived = n, "archived closed work"),
            Err(e) => tracing::warn!(error = %e, "auto-archive failed"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Author;
    use crate::model::Entity;
    use crate::testutil::TestApp;
    use serde_json::{Value, json};

    const DAY: i64 = DAY_MS;
    fn now() -> i64 {
        crate::hlc::wall_ms() as i64
    }

    async fn set(app: &TestApp, entity: Entity, id: &str, fields: Value) {
        let id = id.to_owned();
        app.engine
            .write(Author::user("me"), move |w| {
                for (f, v) in fields.as_object().unwrap() {
                    w.set(entity, &id, f, v.clone())?;
                }
                Ok(())
            })
            .await
            .unwrap();
    }

    async fn close(app: &TestApp, table: &str, id: &str, days_ago: i64) {
        let (table, id) = (table.to_owned(), id.to_owned());
        app.engine
            .db
            .call(move |c| {
                c.execute(
                    &format!("UPDATE {table} SET closed_at = ?1 WHERE id = ?2"),
                    rusqlite::params![now() - days_ago * DAY, id],
                )?;
                Ok(())
            })
            .await
            .unwrap();
    }

    async fn sweep_now(app: &TestApp) -> usize {
        app.engine
            .write(Author::server(), |w| sweep(w, now()))
            .await
            .unwrap()
    }

    async fn archived(app: &TestApp, table: &str, id: &str) -> bool {
        let (table, id) = (table.to_owned(), id.to_owned());
        app.engine
            .db
            .call(move |c| {
                Ok(c.query_row(
                    &format!("SELECT archived_at IS NOT NULL FROM {table} WHERE id = ?1"),
                    [id],
                    |r| r.get(0),
                )?)
            })
            .await
            .unwrap()
    }

    async fn seed() -> TestApp {
        let app = TestApp::new().await;
        set(
            &app,
            Entity::Space,
            "p",
            json!({"name": "Personal", "key": "PER"}),
        )
        .await;
        set(
            &app,
            Entity::Project,
            "old",
            json!({"space_id": "p", "name": "Old", "status": "done"}),
        )
        .await;
        set(
            &app,
            Entity::Project,
            "left",
            json!({"space_id": "p", "name": "Leftovers", "status": "done"}),
        )
        .await;
        for (id, status, project) in [
            ("done", "done", None),
            ("gone", "canceled", None),
            ("fresh", "done", None),
            ("open", "todo", None),
            ("left1", "todo", Some("left")),
        ] {
            set(
                &app,
                Entity::Task,
                id,
                json!({"space_id": "p", "title": id, "status": status, "project_id": project}),
            )
            .await;
        }
        set(&app, Entity::Task, "note", json!({"space_id": "p", "title": "Paper", "kind": "note", "project_id": "old", "status": "done"})).await;
        for (table, id, days) in [
            ("tasks", "done", 40),
            ("tasks", "gone", 31),
            ("tasks", "fresh", 3),
            ("tasks", "note", 60),
            ("projects", "old", 40),
            ("projects", "left", 40),
        ] {
            close(&app, table, id, days).await;
        }
        app
    }

    #[tokio::test]
    async fn nothing_is_archived_until_the_delay_is_set() {
        let app = seed().await;
        assert_eq!(sweep_now(&app).await, 0);
        assert!(!archived(&app, "tasks", "done").await);
    }

    #[tokio::test]
    async fn archives_work_closed_longer_than_the_delay() {
        let app = seed().await;
        set(
            &app,
            Entity::Setting,
            crate::model::SETTINGS_ID,
            json!({"archive_after_days": 30}),
        )
        .await;
        assert_eq!(
            sweep_now(&app).await,
            4,
            "done, gone, note and the old project"
        );
        for (table, id, want) in [
            ("tasks", "done", true),
            ("tasks", "gone", true),
            ("tasks", "note", true),
            ("tasks", "fresh", false),
            ("tasks", "open", false),
            ("tasks", "left1", false),
            ("projects", "old", true),
            ("projects", "left", false),
        ] {
            assert_eq!(archived(&app, table, id).await, want, "{table} {id}");
        }
        assert_eq!(sweep_now(&app).await, 0, "a second sweep finds nothing new");
    }

    #[tokio::test]
    async fn leaves_alone_what_he_unarchived_since_it_closed() {
        let app = seed().await;
        set(
            &app,
            Entity::Setting,
            crate::model::SETTINGS_ID,
            json!({"archive_after_days": 30}),
        )
        .await;
        sweep_now(&app).await;
        set(&app, Entity::Task, "done", json!({"archived_at": null})).await;
        // He unarchived it now, long after it closed: it stays out.
        assert_eq!(sweep_now(&app).await, 0);
        assert!(!archived(&app, "tasks", "done").await);
    }
}
