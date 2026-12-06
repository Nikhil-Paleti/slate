//! The change engine: the one path every write takes.
//!
//! A change sets one field of one row. The engine checks it, keeps it only
//! if its clock beats the field's current clock (last writer wins), records
//! it in the change log and updates the row in its table. Sync pushes from
//! devices and REST writes both come through here, so devices see REST
//! edits and the other way round.

use std::sync::{Arc, Mutex};

use anyhow::Context;
use rusqlite::{OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::db::Db;
use crate::hlc::{self, Clock, Hlc};
use crate::model::{self, Entity, Reject, Writer};

/// Device id the server uses for its own writes.
pub const SERVER_NODE: &str = "server";

/// Clocks further ahead of the server than this are refused, so a device
/// with a wrong clock can't win every future edit.
pub const MAX_CLOCK_LEAD_MS: u64 = 24 * 60 * 60 * 1000;

/// One field of one row, as a device sends it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Change {
    pub entity: String,
    pub id: String,
    pub field: String,
    pub value: Value,
    pub hlc: String,
}

/// What happened to a change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "result", rename_all = "lowercase")]
pub enum Outcome {
    /// Stored: it is now the field's value.
    Accepted,
    /// A newer value already won; nothing changed.
    Stale,
    /// Turned away; the device should drop it and pull.
    Rejected(Reject),
}

/// The server's clock plus the database.
#[derive(Clone)]
pub struct Engine {
    pub db: Db,
    clock: Arc<Mutex<Clock>>,
}

impl Engine {
    /// Starts the engine, moving the server clock past every stored change.
    pub async fn open(db: Db) -> anyhow::Result<Self> {
        let max: Option<String> = db
            .call(|c| Ok(c.query_row("SELECT max(hlc) FROM changes", [], |r| r.get(0))?))
            .await?;
        let mut clock = Clock::new(SERVER_NODE);
        if let Some(max) = max {
            let seen: Hlc = max.parse().context("corrupt hlc in change log")?;
            clock.observe(&seen, hlc::wall_ms());
        }
        Ok(Self {
            db,
            clock: Arc::new(Mutex::new(clock)),
        })
    }

    /// Applies a device's changes in order, in one transaction.
    pub async fn push(
        &self,
        client_id: String,
        changes: Vec<Change>,
    ) -> anyhow::Result<Vec<Outcome>> {
        let clock = self.clock.clone();
        self.db
            .call(move |conn| {
                let tx = conn.transaction()?;
                let mut clock = clock.lock().unwrap_or_else(|e| e.into_inner());
                let wall = hlc::wall_ms();
                let outcomes = changes
                    .iter()
                    .map(|c| apply_remote(&tx, &mut clock, &client_id, c, wall))
                    .collect::<anyhow::Result<Vec<_>>>()?;
                tx.commit()?;
                Ok(outcomes)
            })
            .await
    }

    /// Runs `f` in a transaction with a [`Writer`] that stamps server-side
    /// edits, for the REST API.
    pub async fn write<T, F>(&self, f: F) -> anyhow::Result<T>
    where
        F: FnOnce(&mut LocalWriter<'_>) -> anyhow::Result<T> + Send + 'static,
        T: Send + 'static,
    {
        let clock = self.clock.clone();
        self.db
            .call(move |conn| {
                let tx = conn.transaction()?;
                let mut clock = clock.lock().unwrap_or_else(|e| e.into_inner());
                let mut w = LocalWriter {
                    tx: &tx,
                    clock: &mut clock,
                };
                let out = f(&mut w)?;
                tx.commit()?;
                Ok(out)
            })
            .await
    }
}

/// Writes changes stamped by the server's own clock.
pub struct LocalWriter<'a> {
    tx: &'a Transaction<'a>,
    clock: &'a mut Clock,
}

impl LocalWriter<'_> {
    pub fn tx(&self) -> &Transaction<'_> {
        self.tx
    }

    /// Sets one field. Fails with the rejection if the value is invalid.
    pub fn set(
        &mut self,
        entity: Entity,
        id: &str,
        field: &str,
        value: Value,
    ) -> anyhow::Result<Result<(), Reject>> {
        let wall = hlc::wall_ms();
        let stamp = self.clock.tick(wall);
        match apply(self.tx, entity, id, field, &value, &stamp, Writer::Client)? {
            Outcome::Rejected(r) => Ok(Err(r)),
            Outcome::Accepted if entity == Entity::Issue => {
                assign_number(self.tx, self.clock, id, wall)?;
                Ok(Ok(()))
            }
            _ => Ok(Ok(())),
        }
    }
}

/// Checks and applies a change from a device.
pub fn apply_remote(
    tx: &Transaction<'_>,
    clock: &mut Clock,
    client_id: &str,
    change: &Change,
    wall: u64,
) -> anyhow::Result<Outcome> {
    let reject = |code, msg: String| Ok(Outcome::Rejected(Reject::new(code, msg)));
    let Some(entity) = Entity::parse(&change.entity) else {
        return reject("unknown_entity", format!("no entity {:?}", change.entity));
    };
    if !model::valid_id(&change.id) {
        return reject("invalid_id", "ids are 1-64 letters, digits, _ or -".into());
    }
    let stamp: Hlc = match change.hlc.parse() {
        Ok(h) => h,
        Err(e) => return reject("bad_hlc", e.to_string()),
    };
    if stamp.node != client_id {
        return reject("bad_hlc", "hlc node must be the pushing client's id".into());
    }
    if stamp.ms > wall + MAX_CLOCK_LEAD_MS {
        return reject(
            "clock_skew",
            "this device's clock is more than a day ahead".into(),
        );
    }
    clock.observe(&stamp, wall);
    let outcome = apply(
        tx,
        entity,
        &change.id,
        &change.field,
        &change.value,
        &stamp,
        Writer::Client,
    )?;
    if outcome == Outcome::Accepted && entity == Entity::Issue {
        assign_number(tx, clock, &change.id, wall)?;
    }
    Ok(outcome)
}

/// Gives a new issue the next number (for ids like WRK-12), as a server
/// change so every device learns it. Numbers are global, not per space, so
/// moving an issue between spaces never collides.
fn assign_number(
    tx: &Transaction<'_>,
    clock: &mut Clock,
    id: &str,
    wall: u64,
) -> anyhow::Result<()> {
    let has: bool = tx.query_row(
        "SELECT number IS NOT NULL FROM issues WHERE id = ?1",
        [id],
        |r| r.get(0),
    )?;
    if has {
        return Ok(());
    }
    let next: i64 = tx.query_row("SELECT coalesce(max(number), 0) + 1 FROM issues", [], |r| {
        r.get(0)
    })?;
    let stamp = clock.tick(wall);
    apply(
        tx,
        Entity::Issue,
        id,
        "number",
        &Value::from(next),
        &stamp,
        Writer::Server,
    )?;
    Ok(())
}

/// The core write: validate, last-writer-wins, log, update the row.
pub fn apply(
    tx: &Transaction<'_>,
    entity: Entity,
    id: &str,
    field: &str,
    value: &Value,
    stamp: &Hlc,
    who: Writer,
) -> anyhow::Result<Outcome> {
    let sql_value = match model::check(entity, field, value, who) {
        Ok(v) => v,
        Err(r) => return Ok(Outcome::Rejected(r)),
    };
    let stamp_text = stamp.to_string();

    let current: Option<String> = tx
        .query_row(
            "SELECT hlc FROM changes WHERE entity = ?1 AND entity_id = ?2 AND field = ?3",
            params![entity.as_str(), id, field],
            |r| r.get(0),
        )
        .optional()?;
    if current.is_some_and(|c| c >= stamp_text) {
        return Ok(Outcome::Stale);
    }
    if let Err(r) = check_references(tx, entity, id, field, value)? {
        return Ok(Outcome::Rejected(r));
    }

    // Replace rather than update, so the field gets a fresh seq.
    tx.execute(
        "DELETE FROM changes WHERE entity = ?1 AND entity_id = ?2 AND field = ?3",
        params![entity.as_str(), id, field],
    )?;
    tx.execute(
        "INSERT INTO changes (entity, entity_id, field, value, hlc, client_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            entity.as_str(),
            id,
            field,
            value.to_string(),
            stamp_text,
            stamp.node
        ],
    )?;

    let table = entity.table();
    let ms = stamp.ms as i64;
    tx.execute(
        &format!(
            "INSERT INTO {table} (id, created_at, updated_at) VALUES (?1, ?2, ?2)
             ON CONFLICT (id) DO UPDATE SET
                 created_at = min(created_at, excluded.created_at),
                 updated_at = max(updated_at, excluded.updated_at)"
        ),
        params![id, ms],
    )?;
    // `field` is a known column name: model::check accepted it.
    tx.execute(
        &format!("UPDATE {table} SET {field} = ?1 WHERE id = ?2"),
        params![sql_value, id],
    )?;
    if entity == Entity::Issue && field == "status" {
        tx.execute(
            "UPDATE issues SET completed_at = CASE WHEN status = 'done' THEN ?1 END WHERE id = ?2",
            params![ms, id],
        )?;
    }
    Ok(Outcome::Accepted)
}

/// Checks that ids a field points at exist, and that sub-issues stay one
/// level deep. Deleted rows still count as existing, so a device that
/// hasn't seen a delete yet isn't turned away.
fn check_references(
    tx: &Transaction<'_>,
    entity: Entity,
    id: &str,
    field: &str,
    value: &Value,
) -> anyhow::Result<Result<(), Reject>> {
    let exists = |table: &str, ref_id: &str| -> rusqlite::Result<bool> {
        tx.query_row(
            &format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE id = ?1)"),
            [ref_id],
            |r| r.get(0),
        )
    };
    let missing = |what: &str, ref_id: &str| {
        Err(Reject::new(
            "missing_reference",
            format!("no {what} with id {ref_id:?}; push it first"),
        ))
    };

    let target = match field {
        "space_id" => Some(("spaces", "space")),
        "project_id" => Some(("projects", "project")),
        "parent_id" => Some(("issues", "issue")),
        _ => None,
    };
    if let (Some((table, what)), Some(ref_id)) = (target, value.as_str()) {
        if !exists(table, ref_id)? {
            return Ok(missing(what, ref_id));
        }
    }

    if entity == Entity::Issue && field == "labels" {
        for label in value
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if !exists("labels", label)? {
                return Ok(missing("label", label));
            }
        }
    }

    if entity == Entity::Issue && field == "parent_id" {
        if let Some(parent) = value.as_str() {
            let depth = |msg: &str| Ok(Err(Reject::new("sub_issue_depth", msg)));
            if parent == id {
                return depth("an issue can't be its own parent");
            }
            let grandparent: Option<String> = tx.query_row(
                "SELECT parent_id FROM issues WHERE id = ?1",
                [parent],
                |r| r.get(0),
            )?;
            if grandparent.is_some() {
                return depth("the parent is itself a sub-issue; sub-issues go one level deep");
            }
            let has_children: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM issues WHERE parent_id = ?1 AND deleted = 0)",
                [id],
                |r| r.get(0),
            )?;
            if has_children {
                return depth("this issue has sub-issues, so it can't become one");
            }
        }
    }
    Ok(Ok(()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;
    use serde_json::json;

    fn conn() -> Connection {
        let db = Db::open_in_memory().unwrap();
        db.into_connection()
    }

    fn change(entity: &str, id: &str, field: &str, value: Value, ms: u64, node: &str) -> Change {
        Change {
            entity: entity.into(),
            id: id.into(),
            field: field.into(),
            value,
            hlc: Hlc {
                ms,
                counter: 0,
                node: node.into(),
            }
            .to_string(),
        }
    }

    const WALL: u64 = 1_800_000_000_000;

    fn push(conn: &mut Connection, client: &str, changes: &[Change]) -> Vec<Outcome> {
        let tx = conn.transaction().unwrap();
        let mut clock = Clock::new(SERVER_NODE);
        let out = changes
            .iter()
            .map(|c| apply_remote(&tx, &mut clock, client, c, WALL).unwrap())
            .collect();
        tx.commit().unwrap();
        out
    }

    fn title(conn: &Connection, id: &str) -> String {
        conn.query_row("SELECT title FROM issues WHERE id = ?1", [id], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn newer_value_wins_older_is_stale() {
        let mut c = conn();
        let out = push(
            &mut c,
            "mac",
            &[
                change("issue", "i1", "title", json!("first"), WALL, "mac"),
                change("issue", "i1", "title", json!("second"), WALL + 5, "mac"),
                change("issue", "i1", "title", json!("late"), WALL + 1, "mac"),
            ],
        );
        assert_eq!(
            out,
            vec![Outcome::Accepted, Outcome::Accepted, Outcome::Stale]
        );
        assert_eq!(title(&c, "i1"), "second");
        let rows: i64 = c
            .query_row(
                "SELECT count(*) FROM changes WHERE field = 'title'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rows, 1, "one log row per field");
    }

    #[test]
    fn edits_to_different_fields_both_survive() {
        let mut c = conn();
        push(
            &mut c,
            "mac",
            &[change(
                "issue",
                "i1",
                "title",
                json!("from mac"),
                WALL,
                "mac",
            )],
        );
        push(
            &mut c,
            "phone",
            &[change(
                "issue",
                "i1",
                "status",
                json!("done"),
                WALL - 50,
                "phone",
            )],
        );
        let (t, s, done): (String, String, Option<i64>) = c
            .query_row("SELECT title, status, completed_at FROM issues", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .unwrap();
        assert_eq!((t.as_str(), s.as_str()), ("from mac", "done"));
        assert_eq!(done, Some((WALL - 50) as i64));
    }

    #[test]
    fn a_winning_edit_gets_a_fresh_seq() {
        let mut c = conn();
        push(
            &mut c,
            "mac",
            &[
                change("space", "s1", "name", json!("Work"), WALL, "mac"),
                change("space", "s1", "key", json!("WRK"), WALL, "mac"),
                change("space", "s1", "name", json!("Job"), WALL + 1, "mac"),
            ],
        );
        let order: Vec<String> = c
            .prepare("SELECT field FROM changes ORDER BY seq")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(order, ["key", "name"]);
    }

    #[test]
    fn rejects_bad_changes() {
        let mut c = conn();
        let codes: Vec<_> = push(
            &mut c,
            "mac",
            &[
                change("widget", "w", "name", json!("x"), WALL, "mac"),
                change("issue", "bad id", "title", json!("x"), WALL, "mac"),
                change("issue", "i1", "title", json!("x"), WALL, "phone"),
                change(
                    "issue",
                    "i1",
                    "title",
                    json!("x"),
                    WALL + MAX_CLOCK_LEAD_MS + 1,
                    "mac",
                ),
                change("issue", "i1", "number", json!(3), WALL, "mac"),
                change("issue", "i1", "priority", json!(9), WALL, "mac"),
            ],
        )
        .into_iter()
        .map(|o| match o {
            Outcome::Rejected(r) => r.code,
            other => panic!("{other:?}"),
        })
        .collect();
        assert_eq!(
            codes,
            [
                "unknown_entity",
                "invalid_id",
                "bad_hlc",
                "clock_skew",
                "read_only",
                "invalid_value"
            ]
        );
        let rows: i64 = c
            .query_row("SELECT count(*) FROM issues", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 0);
    }

    fn codes(out: Vec<Outcome>) -> Vec<&'static str> {
        out.into_iter()
            .map(|o| match o {
                Outcome::Rejected(r) => r.code,
                Outcome::Accepted => "ok",
                Outcome::Stale => "stale",
            })
            .collect()
    }

    #[test]
    fn references_must_exist() {
        let mut c = conn();
        let out = push(
            &mut c,
            "mac",
            &[
                change("issue", "i1", "space_id", json!("s1"), WALL, "mac"),
                change("space", "s1", "name", json!("Work"), WALL, "mac"),
                change("issue", "i1", "space_id", json!("s1"), WALL + 1, "mac"),
                change("issue", "i1", "project_id", json!("p1"), WALL, "mac"),
                change("issue", "i1", "labels", json!(["l1"]), WALL, "mac"),
                change("label", "l1", "name", json!("bug"), WALL, "mac"),
                change("issue", "i1", "labels", json!(["l1"]), WALL + 1, "mac"),
                change("issue", "i1", "project_id", json!(null), WALL, "mac"),
            ],
        );
        assert_eq!(
            codes(out),
            [
                "missing_reference",
                "ok",
                "ok",
                "missing_reference",
                "missing_reference",
                "ok",
                "ok",
                "ok"
            ]
        );
    }

    #[test]
    fn sub_issues_go_one_level_deep() {
        let mut c = conn();
        let t = |id: &str| change("issue", id, "title", json!(id), WALL, "mac");
        push(&mut c, "mac", &[t("a"), t("b"), t("c"), t("d")]);
        let parent = |id: &str, p: &str, ms| change("issue", id, "parent_id", json!(p), ms, "mac");
        let out = push(
            &mut c,
            "mac",
            &[
                parent("b", "a", WALL + 1), // b under a
                parent("c", "b", WALL + 1), // c under b: too deep
                parent("a", "d", WALL + 1), // a has children: can't move under d
                parent("d", "d", WALL + 1), // own parent
                parent("c", "a", WALL + 2), // c under a: fine
            ],
        );
        assert_eq!(
            codes(out),
            [
                "ok",
                "sub_issue_depth",
                "sub_issue_depth",
                "sub_issue_depth",
                "ok"
            ]
        );
    }

    #[test]
    fn new_issues_get_numbers_once() {
        let mut c = conn();
        push(
            &mut c,
            "mac",
            &[
                change("issue", "a", "title", json!("a"), WALL, "mac"),
                change("issue", "a", "status", json!("done"), WALL, "mac"),
                change("issue", "b", "title", json!("b"), WALL, "mac"),
            ],
        );
        let numbers: Vec<(String, i64)> = c
            .prepare("SELECT id, number FROM issues ORDER BY id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(numbers, [("a".to_string(), 1), ("b".to_string(), 2)]);
        let logged: String = c
            .query_row(
                "SELECT client_id FROM changes WHERE entity_id = 'b' AND field = 'number'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(logged, SERVER_NODE, "devices learn the number through sync");
    }

    #[tokio::test]
    async fn engine_clock_starts_past_stored_changes() {
        let db = Db::open_in_memory().unwrap();
        let engine = Engine::open(db.clone()).await.unwrap();
        let out = engine
            .push(
                "mac".into(),
                vec![change(
                    "issue",
                    "i1",
                    "title",
                    json!("x"),
                    hlc::wall_ms() + 1000,
                    "mac",
                )],
            )
            .await
            .unwrap();
        assert_eq!(out, vec![Outcome::Accepted]);
        let reopened = Engine::open(db).await.unwrap();
        reopened
            .write(|w| {
                w.set(Entity::Issue, "i1", "title", json!("server edit"))?
                    .unwrap();
                Ok(())
            })
            .await
            .unwrap();
        let t = reopened.db.call(|c| Ok(title(c, "i1"))).await.unwrap();
        assert_eq!(t, "server edit", "server's later write beats the device's");
    }
}
