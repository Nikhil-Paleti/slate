//! Removes pictures that no text shows any more, once he has said after how
//! many days. Until then they're all kept.

use std::collections::HashSet;

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;

use super::{Files, record};
use crate::archive::{DAY_MS, SWEEP_EVERY};
use crate::engine::{Author, Engine, LocalWriter};
use crate::model::{Entity, SETTINGS_ID};

/// Every text that can show a picture.
const TEXTS: &[(&str, &str)] = &[
    ("tasks", "description"),
    ("projects", "description"),
    ("interests", "notes"),
    ("habits", "notes"),
];

/// The pictures shown somewhere. A deleted card's text doesn't count, an
/// archived one's does.
fn shown(c: &Connection) -> rusqlite::Result<HashSet<String>> {
    let mut shown = HashSet::new();
    for (table, field) in TEXTS {
        let mut rows = c.prepare(&format!(
            "SELECT {field} FROM {table}
             WHERE deleted = 0 AND instr({field}, '(slate-file:') > 0"
        ))?;
        for text in rows.query_map([], |r| r.get::<_, String>(0))? {
            shown.extend(record::shown_in(&text?).map(str::to_owned));
        }
    }
    Ok(shown)
}

/// Notes when each picture was last seen in use, deletes those out of use
/// for as long as he set, and returns the ids whose bytes should go.
fn mark(w: &mut LocalWriter<'_>, now: i64) -> anyhow::Result<Vec<String>> {
    let shown = shown(w.tx())?;
    let days: Option<i64> = w
        .tx()
        .query_row(
            "SELECT remove_files_after_days FROM settings WHERE id = ?1 AND deleted = 0",
            [SETTINGS_ID],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    let kept: Vec<(String, Option<i64>)> = w
        .tx()
        .prepare("SELECT id, unused_since FROM files WHERE deleted = 0")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (id, since) in kept {
        let now_since = match since {
            _ if shown.contains(&id) => None,
            Some(since) => Some(since),
            None => Some(now),
        };
        if now_since != since {
            w.tx().execute(
                "UPDATE files SET unused_since = ?1 WHERE id = ?2",
                params![now_since, id],
            )?;
        }
        if let (Some(since), Some(days)) = (now_since, days)
            && since <= now - days * DAY_MS
        {
            w.set(Entity::File, &id, "deleted", json!(true))?;
        }
    }
    let gone = w
        .tx()
        .prepare("SELECT id FROM files WHERE deleted = 1 AND unused_since IS NOT NULL")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(gone)
}

impl Files {
    /// One sweep: how many pictures' bytes it removed. A picture whose
    /// bytes can't be removed is tried again on the next one.
    pub async fn sweep(&self, engine: &Engine, now: i64) -> anyhow::Result<usize> {
        let _changing = self.changing.lock().await;
        let gone = engine
            .write(Author::server(), move |w| mark(w, now))
            .await?;
        let mut removed = Vec::new();
        for id in gone {
            match self.store.remove(&id).await {
                Ok(()) => removed.push(id),
                Err(e) => tracing::warn!(id, error = %e, "couldn't remove a picture"),
            }
        }
        let n = removed.len();
        if n > 0 {
            engine
                .write(Author::server(), move |w| {
                    for id in removed {
                        w.tx()
                            .execute("UPDATE files SET unused_since = NULL WHERE id = ?1", [id])?;
                    }
                    Ok(())
                })
                .await?;
        }
        Ok(n)
    }

    /// Sweeps now and then every [`SWEEP_EVERY`], until the server shuts
    /// down.
    pub async fn keep_sweeping(self, engine: Engine) {
        let mut closing = engine.closing();
        let mut every = tokio::time::interval(SWEEP_EVERY);
        loop {
            tokio::select! {
                _ = every.tick() => {}
                _ = closing.changed() => return,
            }
            match self.sweep(&engine, crate::hlc::wall_ms() as i64).await {
                Ok(0) => {}
                Ok(n) => tracing::info!(removed = n, "removed pictures nothing shows"),
                Err(e) => tracing::warn!(error = %e, "looking for unused pictures failed"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{OWNER, PNG, TestApp};

    const DAY: i64 = DAY_MS;

    async fn add(files: &Files, engine: &Engine, id: &str) {
        let body = futures_util::stream::iter([Ok::<_, ()>(PNG.into())]);
        let got = files.receive(body, None).await.unwrap();
        let me = Author::user(OWNER);
        files.keep(engine, me, id, "a.png", got).await.unwrap();
    }

    async fn set(engine: &Engine, entity: Entity, id: &str, field: &str, value: serde_json::Value) {
        let (id, field) = (id.to_owned(), field.to_owned());
        engine
            .write(Author::user(OWNER), move |w| {
                w.set(entity, &id, &field, value)
            })
            .await
            .unwrap();
    }

    async fn live(engine: &Engine) -> Vec<String> {
        engine
            .db
            .call(|c| {
                let mut q = c.prepare("SELECT id FROM files WHERE deleted = 0 ORDER BY id")?;
                Ok(q.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?)
            })
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn removes_only_what_nothing_has_shown_for_that_long() {
        let tmp = tempfile::tempdir().unwrap();
        let files = Files::in_folder(tmp.path()).unwrap();
        let engine = TestApp::new().await.engine;
        for id in ["in-task", "in-topic", "in-area", "in-habit", "loose"] {
            add(&files, &engine, id).await;
        }
        set(&engine, Entity::Space, "s", "name", json!("Home")).await;
        for (entity, id, field, file) in [
            (Entity::Task, "t", "description", "in-task"),
            (Entity::Project, "p", "description", "in-topic"),
            (Entity::Interest, "i", "notes", "in-area"),
            (Entity::Habit, "h", "notes", "in-habit"),
        ] {
            if matches!(entity, Entity::Task | Entity::Project) {
                set(&engine, entity, id, "space_id", json!("s")).await;
            }
            set(
                &engine,
                entity,
                id,
                field,
                json!(record::markdown(file, "")),
            )
            .await;
        }

        // Nothing goes until he says after how long.
        assert_eq!(files.sweep(&engine, DAY).await.unwrap(), 0);
        assert_eq!(files.sweep(&engine, 900 * DAY).await.unwrap(), 0);
        assert_eq!(live(&engine).await.len(), 5);

        let days = "remove_files_after_days";
        set(&engine, Entity::Setting, SETTINGS_ID, days, json!(30)).await;
        assert_eq!(files.sweep(&engine, 31 * DAY - 1).await.unwrap(), 0);
        assert_eq!(files.sweep(&engine, 31 * DAY).await.unwrap(), 1);
        assert_eq!(live(&engine).await.len(), 4);
        assert!(files.store.open("loose").await.unwrap().is_none());
        assert_eq!(files.sweep(&engine, 31 * DAY).await.unwrap(), 0);

        // Taken out of its text and put back, its days start over.
        set(&engine, Entity::Task, "t", "description", json!("")).await;
        files.sweep(&engine, 40 * DAY).await.unwrap();
        let again = json!(record::markdown("in-task", ""));
        set(&engine, Entity::Task, "t", "description", again).await;
        files.sweep(&engine, 60 * DAY).await.unwrap();
        set(&engine, Entity::Task, "t", "deleted", json!(true)).await;
        assert_eq!(files.sweep(&engine, 75 * DAY).await.unwrap(), 0);
        assert_eq!(files.sweep(&engine, 105 * DAY).await.unwrap(), 1);
        assert_eq!(live(&engine).await, ["in-area", "in-habit", "in-topic"]);

        // Sent again, it's back, and has all its days before it.
        add(&files, &engine, "loose").await;
        assert_eq!(files.sweep(&engine, 106 * DAY).await.unwrap(), 0);
        assert!(files.store.open("loose").await.unwrap().is_some());
    }
}
