//! The change engine: the one path every write takes.
//!
//! A change sets one field of one row. The engine checks it, keeps it only
//! if its clock beats the field's current clock (last writer wins), records
//! it in the change log and updates the row in its table. Sync pushes from
//! devices and REST writes both come through here, so devices see REST
//! edits and the other way round.

use std::sync::{Arc, Mutex};

use anyhow::Context;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::watch;

use crate::db::Db;
use crate::hlc::{self, Clock, Hlc};
use crate::model::{self, Entity, Reject, Writer};

/// Device id the server uses for its own writes.
pub const SERVER_NODE: &str = "server";

/// Clocks further ahead of the server than this are refused, so a device
/// with a wrong clock can't win every edit made after it for long. Devices
/// already stamp by the server's time once they're 30 seconds off.
pub const MAX_CLOCK_LEAD_MS: u64 = 5 * 60 * 1000;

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
    /// The change log's newest seq, so open streams can tell devices to pull.
    cursor: watch::Sender<i64>,
    /// Set when the server shuts down, so open streams end.
    closing: watch::Sender<bool>,
}

impl Engine {
    /// Starts the engine, moving the server clock past every stored change.
    pub async fn open(db: Db) -> anyhow::Result<Self> {
        let (max, cursor): (Option<String>, i64) = db
            .call(|c| {
                let max = c.query_row("SELECT max(hlc) FROM changes", [], |r| r.get(0))?;
                let cursor = skip_ahead(c, hlc::wall_ms() as i64)?;
                Ok((max, cursor))
            })
            .await?;
        let mut clock = Clock::new(SERVER_NODE);
        if let Some(max) = max {
            let seen: Hlc = max.parse().context("corrupt hlc in change log")?;
            clock.observe(&seen, hlc::wall_ms());
        }
        Ok(Self {
            db,
            clock: Arc::new(Mutex::new(clock)),
            cursor: watch::Sender::new(cursor),
            closing: watch::Sender::new(false),
        })
    }

    /// Watches the change log's newest seq. It moves after every write that
    /// logged a change.
    pub fn subscribe(&self) -> watch::Receiver<i64> {
        self.cursor.subscribe()
    }

    /// Watches for shutdown.
    pub fn closing(&self) -> watch::Receiver<bool> {
        self.closing.subscribe()
    }

    /// Ends open change streams, so a graceful shutdown doesn't wait on them.
    pub fn close(&self) {
        self.closing.send_replace(true);
    }

    fn announce(&self, seq: i64) {
        self.cursor.send_if_modified(|current| {
            let moved = seq > *current;
            if moved {
                *current = seq;
            }
            moved
        });
    }

    /// Applies a device's changes in order, in one transaction.
    pub async fn push(
        &self,
        author: Author,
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
                    .map(|c| apply_remote(&tx, &mut clock, &author, &client_id, c, wall))
                    .collect::<anyhow::Result<Vec<_>>>()?;
                settle_timers(&tx, &mut clock, wall)?;
                tx.commit()?;
                Ok((outcomes, last_seq(conn)?))
            })
            .await
            .map(|(outcomes, seq)| {
                self.announce(seq);
                outcomes
            })
    }

    /// Runs `f` in a transaction with a [`Writer`] that stamps server-side
    /// edits, for the REST API. An error from `f` rolls everything back.
    pub async fn write<T, F>(&self, author: Author, f: F) -> anyhow::Result<T>
    where
        F: FnOnce(&mut LocalWriter<'_>) -> anyhow::Result<T> + Send + 'static,
        T: Send + 'static,
    {
        self.run(author, true, f).await
    }

    /// Runs `f` like [`Engine::write`] but always rolls back, so a caller
    /// can see what a write would do (a dry run). Devices never hear of it.
    pub async fn preview<T, F>(&self, author: Author, f: F) -> anyhow::Result<T>
    where
        F: FnOnce(&mut LocalWriter<'_>) -> anyhow::Result<T> + Send + 'static,
        T: Send + 'static,
    {
        self.run(author, false, f).await
    }

    async fn run<T, F>(&self, author: Author, commit: bool, f: F) -> anyhow::Result<T>
    where
        F: FnOnce(&mut LocalWriter<'_>) -> anyhow::Result<T> + Send + 'static,
        T: Send + 'static,
    {
        let clock = self.clock.clone();
        let (out, seq) = self
            .db
            .call(move |conn| {
                let tx = conn.transaction()?;
                let mut clock = clock.lock().unwrap_or_else(|e| e.into_inner());
                let mut w = LocalWriter {
                    tx: &tx,
                    clock: &mut clock,
                    author: &author,
                    ids: None,
                };
                let out = f(&mut w)?;
                settle_timers(&tx, &mut clock, hlc::wall_ms())?;
                if !commit {
                    // Dropping the transaction rolls it back.
                    return Ok((out, None));
                }
                tx.commit()?;
                Ok((out, Some(last_seq(conn)?)))
            })
            .await?;
        if let Some(seq) = seq {
            self.announce(seq);
        }
        Ok(out)
    }
}

/// Runs `f` with a writer inside a schema migration's transaction, so a
/// Rust migration step logs its rows as changes that devices pull like any
/// other. The clock starts past every stored change, as [`Engine::open`]
/// does, and the changes are slate's own.
pub fn write_in_migration<T>(
    tx: &Transaction<'_>,
    f: impl FnOnce(&mut LocalWriter<'_>) -> anyhow::Result<T>,
) -> anyhow::Result<T> {
    let max: Option<String> = tx.query_row("SELECT max(hlc) FROM changes", [], |r| r.get(0))?;
    let mut clock = Clock::new(SERVER_NODE);
    if let Some(max) = max {
        let seen: Hlc = max.parse().context("corrupt hlc in change log")?;
        clock.observe(&seen, hlc::wall_ms());
    }
    let author = Author::server();
    let mut w = LocalWriter {
        tx,
        clock: &mut clock,
        author: &author,
        ids: None,
    };
    f(&mut w)
}

/// The start of every id derived from `seed`: a stable 64-bit hash
/// (FNV-1a) of it, so it is the same on every run and every build.
pub fn id_prefix(seed: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in seed.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("k{h:016x}")
}

/// An id that every device works out the same way from `seed`, so rows
/// made apart for the same thing are one row: `<kind>_` and a 128-bit
/// hash (two FNV-1a passes) in hex.
pub fn stable_id(kind: &str, seed: &str) -> String {
    let fnv = |basis: u64| {
        seed.bytes().fold(basis, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        })
    };
    format!(
        "{kind}_{:016x}{:016x}",
        fnv(0xcbf2_9ce4_8422_2325),
        fnv(0x6c62_272e_07bb_0142)
    )
}

/// The `n`th id (from 1) derived from a prefix.
pub fn derived_id(prefix: &str, n: u32) -> String {
    format!("{prefix}-{n}")
}

/// Moves the change log's next seq past `floor` (the clock at start, in
/// Unix ms) and notes the jump in log_gaps. A device can then tell a copy
/// restored from a backup, which hands out its old seqs again, from the
/// log it pulled from. Returns the log's newest seq.
fn skip_ahead(conn: &mut Connection, floor: i64) -> rusqlite::Result<i64> {
    let tx = conn.transaction()?;
    let last = last_seq(&tx)?;
    if floor <= last {
        return Ok(last);
    }
    tx.execute(
        "INSERT INTO log_gaps (after, upto) VALUES (?1, ?2)",
        params![last, floor],
    )?;
    let moved = tx.execute(
        "UPDATE sqlite_sequence SET seq = ?1 WHERE name = 'changes'",
        [floor],
    )?;
    if moved == 0 {
        tx.execute(
            "INSERT INTO sqlite_sequence (name, seq) VALUES ('changes', ?1)",
            [floor],
        )?;
    }
    tx.commit()?;
    Ok(floor)
}

/// Whether `since` is a cursor this copy of the log could have given out:
/// 0, or at most its newest seq and not inside a jump.
pub(crate) fn known_cursor(conn: &Connection, since: i64) -> rusqlite::Result<bool> {
    if since == 0 {
        return Ok(true);
    }
    if since > last_seq(conn)? {
        return Ok(false);
    }
    let inside: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM log_gaps WHERE after < ?1 AND ?1 < upto)",
        [since],
        |r| r.get(0),
    )?;
    Ok(!inside)
}

/// The newest seq in the change log, 0 when it's empty. AUTOINCREMENT
/// keeps it in sqlite_sequence, which survives the log's row replacement.
pub(crate) fn last_seq(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row(
        "SELECT coalesce((SELECT seq FROM sqlite_sequence WHERE name = 'changes'), 0)",
        [],
        |r| r.get(0),
    )
}

/// Who made a change: the person, and the token or app they used, if any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Author {
    pub user: String,
    pub agent: Option<String>,
    /// Through the MCP endpoint: an agent's tool call, not one of his own
    /// devices or the CLI.
    pub mcp: bool,
}

impl Author {
    pub fn user(user: impl Into<String>) -> Self {
        Author {
            user: user.into(),
            agent: None,
            mcp: false,
        }
    }

    /// slate itself, for values it fills in (task numbers).
    pub fn server() -> Self {
        Author::user(SERVER_NODE)
    }
}

/// Writes changes stamped by the server's own clock.
pub struct LocalWriter<'a> {
    tx: &'a Transaction<'a>,
    clock: &'a mut Clock,
    author: &'a Author,
    /// Set by [`LocalWriter::derive_ids`]: new ids come from this prefix and
    /// a count instead of at random.
    ids: Option<(String, u32)>,
}

impl LocalWriter<'_> {
    /// An id for a new row: random, or the next derived one.
    pub fn new_id(&mut self) -> String {
        match &mut self.ids {
            None => uuid::Uuid::now_v7().to_string(),
            Some((prefix, n)) => {
                *n += 1;
                derived_id(prefix, *n)
            }
        }
    }

    /// Makes every later [`LocalWriter::new_id`] in this write follow from
    /// `seed`, so running the same write again makes the same ids.
    pub fn derive_ids(&mut self, seed: &str) {
        self.ids = Some((id_prefix(seed), 0));
    }
    pub fn tx(&self) -> &Transaction<'_> {
        self.tx
    }

    /// Sets one field. A rejected value comes back as an error holding the
    /// [`Reject`], and the whole write rolls back.
    pub fn set(
        &mut self,
        entity: Entity,
        id: &str,
        field: &str,
        value: Value,
    ) -> anyhow::Result<()> {
        let wall = hlc::wall_ms();
        let stamp = self.clock.tick(wall);
        let who = (Writer::Client, self.author);
        match apply(self.tx, entity, id, field, &value, &stamp, who)? {
            Outcome::Rejected(r) => Err(r.into()),
            Outcome::Accepted if entity == Entity::Task => {
                assign_number(self.tx, self.clock, id, wall)
            }
            _ => Ok(()),
        }
    }
}

/// Checks and applies a change from a device.
pub fn apply_remote(
    tx: &Transaction<'_>,
    clock: &mut Clock,
    author: &Author,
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
            "this device's clock is more than 5 minutes ahead".into(),
        );
    }
    // A start or end in the future would win the one-timer-per-task rule
    // and stretch every report, so devices get the same check as the API.
    if entity == Entity::TimeEntry
        && matches!(change.field.as_str(), "started_at" | "ended_at")
        && change
            .value
            .as_i64()
            .is_some_and(|t| t > wall as i64 + crate::timer::SLACK_MS)
    {
        return reject("invalid_time", format!("{} is in the future", change.field));
    }
    // A purged row stays gone: a device that missed the purge can't make
    // it again (src/purge.rs).
    let purged: bool = tx
        .prepare_cached("SELECT EXISTS (SELECT 1 FROM purged_ids WHERE entity = ?1 AND id = ?2)")?
        .query_row(params![entity.as_str(), change.id], |r| r.get(0))?;
    if purged {
        let what = entity.as_str();
        return reject(
            "purged",
            format!(
                "{what} {:?} was purged from this server for good",
                change.id
            ),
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
        (Writer::Client, author),
    )?;
    if outcome == Outcome::Accepted && entity == Entity::Task {
        assign_number(tx, clock, &change.id, wall)?;
    }
    Ok(outcome)
}

/// Gives a task the next number in its space (for ids like WRK-12), as a
/// server change so every device learns it. A task gets its number once it
/// has a space, and a new one when it moves to another space (the move clears
/// the old number in `apply`). A per-space counter hands numbers out, so one
/// is never reused in a space, even after a delete or a move.
fn assign_number(
    tx: &Transaction<'_>,
    clock: &mut Clock,
    id: &str,
    wall: u64,
) -> anyhow::Result<()> {
    let (space, has): (Option<String>, bool) = tx.query_row(
        "SELECT space_id, number IS NOT NULL FROM tasks WHERE id = ?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let Some(space) = space else {
        return Ok(());
    };
    if has {
        return Ok(());
    }
    let next: i64 = tx.query_row(
        "INSERT INTO task_counters (space_id, last) VALUES (?1, 1)
         ON CONFLICT (space_id) DO UPDATE SET last = last + 1
         RETURNING last",
        [space],
        |r| r.get(0),
    )?;
    let stamp = clock.tick(wall);
    apply(
        tx,
        Entity::Task,
        id,
        "number",
        &Value::from(next),
        &stamp,
        (Writer::Server, &Author::server()),
    )?;
    Ok(())
}

/// Keeps one timer running per task. A timer on a deleted task stops when
/// the task was deleted, so it can't run on where no one sees it. Two
/// devices apart can each start one on the same task; once both have
/// pushed, the one that started first keeps running and the later one is
/// deleted, so the same stretch isn't counted twice. Timers on different
/// tasks all keep running. These are server changes, so every device
/// learns them. Runs at the end of every write, after all of a push's
/// changes, so an entry added by hand isn't mistaken for a running timer
/// halfway.
pub fn settle_timers(tx: &Transaction<'_>, clock: &mut Clock, wall: u64) -> anyhow::Result<()> {
    let orphans: Vec<(String, i64, Option<String>)> = tx
        .prepare_cached(
            "SELECT e.id, e.started_at, d.hlc FROM timeentries e
             LEFT JOIN tasks i ON i.id = e.task_id
             LEFT JOIN changes d
               ON d.entity = 'task' AND d.entity_id = e.task_id AND d.field = 'deleted'
             WHERE e.ended_at IS NULL AND e.started_at IS NOT NULL AND e.deleted = 0
               AND e.task_id IS NOT NULL AND (i.id IS NULL OR i.deleted = 1)",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    for (id, started, deleted) in orphans {
        // When the delete happened, never in the future or before the start.
        let at = deleted
            .and_then(|h| h.parse::<Hlc>().ok())
            .map_or(wall, |h| h.ms.min(wall));
        let stamp = clock.tick(wall);
        apply(
            tx,
            Entity::TimeEntry,
            &id,
            "ended_at",
            &Value::from((at as i64).max(started)),
            &stamp,
            (Writer::Server, &Author::server()),
        )?;
    }

    let running: Vec<(String, String)> = tx
        .prepare_cached(
            "SELECT id, task_id FROM timeentries
             WHERE ended_at IS NULL AND started_at IS NOT NULL AND deleted = 0
               AND task_id IS NOT NULL
             ORDER BY task_id, started_at, id",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for pair in running.windows(2) {
        let [(_, first), (id, task)] = pair else {
            continue;
        };
        if first != task {
            continue;
        }
        let stamp = clock.tick(wall);
        apply(
            tx,
            Entity::TimeEntry,
            id,
            "deleted",
            &Value::from(true),
            &stamp,
            (Writer::Server, &Author::server()),
        )?;
    }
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
    (who, author): (Writer, &Author),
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
        "INSERT INTO changes (entity, entity_id, field, value, hlc, client_id, author, agent)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            entity.as_str(),
            id,
            field,
            value.to_string(),
            stamp_text,
            stamp.node,
            author.user,
            author.agent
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
    // Moving a task to another space drops its old number first, so it
    // can't clash with UNIQUE (space_id, number), and assign_number then gives
    // it the next number in the new space. The old number is kept as a
    // former id, so WRK-3 still finds the task after it becomes PER-20.
    if entity == Entity::Task && field == "space_id" {
        tx.execute(
            "INSERT OR IGNORE INTO task_former_ids (space_id, number, task_id)
             SELECT space_id, number, id FROM tasks
             WHERE id = ?1 AND space_id IS NOT ?2
               AND space_id IS NOT NULL AND number IS NOT NULL",
            params![id, sql_value],
        )?;
        tx.execute(
            "UPDATE tasks SET number = NULL WHERE id = ?1 AND space_id IS NOT ?2",
            params![id, sql_value],
        )?;
    }
    // Reopening archived work brings it back: an open task hidden in the
    // archive is easy to lose. Old Rust migrations run on a schema without it.
    let reopened_archived = matches!(entity, Entity::Task | Entity::Project)
        && field == "status"
        && is_open(value)
        && has_column(tx, table, "archived_at")?
        && tx
            .query_row(
                &format!(
                    "SELECT status IN ('done', 'canceled') AND archived_at IS NOT NULL
                     FROM {table} WHERE id = ?1"
                ),
                [id],
                |r| r.get::<_, bool>(0),
            )
            .optional()?
            .unwrap_or(false);
    let moved_from: Option<Option<String>> = if entity == Entity::Task && field == "project_id" {
        Some(
            tx.query_row("SELECT project_id FROM tasks WHERE id = ?1", [id], |r| {
                r.get(0)
            })?,
        )
    } else {
        None
    };
    // An entry made through an agent's tool call names the agent: the
    // first time it gets a task, from an MCP write by a named agent. His
    // own devices, the CLI included, leave it unset.
    let agent_made = entity == Entity::TimeEntry
        && field == "task_id"
        && author.mcp
        && author.agent.is_some()
        && tx
            .query_row(
                "SELECT task_id IS NULL FROM timeentries WHERE id = ?1",
                [id],
                |r| r.get::<_, bool>(0),
            )
            .optional()?
            .unwrap_or(false);
    // `field` is a known column name: model::check accepted it.
    tx.execute(
        &format!("UPDATE {table} SET {field} = ?1 WHERE id = ?2"),
        params![sql_value, id],
    )?;
    // Old Rust migrations write through here on a schema without closed_at.
    if matches!(entity, Entity::Task | Entity::Project)
        && field == "status"
        && has_column(tx, table, "closed_at")?
    {
        // Closed at the first done or canceled; open work has none.
        tx.execute(
            &format!(
                "UPDATE {table} SET closed_at = CASE WHEN status IN ('done', 'canceled')
                     THEN coalesce(closed_at, ?1) END WHERE id = ?2"
            ),
            params![ms, id],
        )?;
    }
    if entity == Entity::Task && field == "status" {
        tx.execute(
            "UPDATE tasks SET completed_at = CASE WHEN status = 'done' THEN ?1 END WHERE id = ?2",
            params![ms, id],
        )?;
    }
    if let Some(from) = moved_from {
        follow_project(tx, id, from.as_deref(), stamp)?;
    }
    if agent_made {
        let at = Hlc {
            ms: stamp.ms,
            counter: stamp.counter,
            node: SERVER_NODE.into(),
        };
        apply(
            tx,
            Entity::TimeEntry,
            id,
            "agent",
            &Value::String(author.agent.clone().unwrap_or_default()),
            &at,
            (Writer::Server, author),
        )?;
    }
    if reopened_archived {
        // Stamped at the reopen itself, so an archive made after it, on
        // another device, still wins.
        let at = Hlc {
            ms: stamp.ms,
            counter: stamp.counter,
            node: SERVER_NODE.into(),
        };
        apply(
            tx,
            entity,
            id,
            "archived_at",
            &Value::Null,
            &at,
            (Writer::Server, author),
        )?;
    }
    Ok(Outcome::Accepted)
}

/// Whether a status value is an open one, for tasks and projects alike.
fn is_open(status: &Value) -> bool {
    status
        .as_str()
        .is_some_and(|s| s != "done" && s != "canceled")
}

/// Whether `table` has `column`: Rust migrations run today's engine on the
/// schema as it stood when they shipped.
fn has_column(tx: &Transaction<'_>, table: &str, column: &str) -> rusqlite::Result<bool> {
    tx.prepare_cached("SELECT EXISTS (SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2)")?
        .query_row([table, column], |r| r.get(0))
}

/// After a task moves into a project it drops its own interest, since it
/// takes the project's. After it leaves one it keeps the project's interest
/// as its own, so it stays on that interest's page. These are server
/// changes stamped at the move itself, so a later change to the task's
/// interest, from the same push or the same write, still wins. The drop is
/// the exception when the interest was set later than the move (on a device
/// that hadn't seen it yet): it's stamped just past that set, since a task
/// in a project can't keep an interest of its own, whatever came first.
fn follow_project(
    tx: &Transaction<'_>,
    id: &str,
    from: Option<&str>,
    stamp: &Hlc,
) -> anyhow::Result<()> {
    let (project, own): (Option<String>, Option<String>) = tx.query_row(
        "SELECT project_id, interest_id FROM tasks WHERE id = ?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let interest = match (&project, from) {
        (Some(_), _) if own.is_some() => Value::Null,
        (None, Some(from)) if own.is_none() => {
            let theirs: Option<String> = tx
                .query_row(
                    "SELECT interest_id FROM projects WHERE id = ?1 AND deleted = 0",
                    [from],
                    |r| r.get(0),
                )
                .optional()?
                .flatten();
            match theirs {
                Some(i) => Value::from(i),
                None => return Ok(()),
            }
        }
        _ => return Ok(()),
    };
    let mut at = Hlc {
        ms: stamp.ms,
        counter: stamp.counter,
        node: SERVER_NODE.into(),
    };
    if interest.is_null() {
        let current: Option<Hlc> = tx
            .query_row(
                "SELECT hlc FROM changes
                 WHERE entity = 'task' AND entity_id = ?1 AND field = 'interest_id'",
                [id],
                |r| r.get::<_, String>(0),
            )
            .optional()?
            .and_then(|h| h.parse().ok());
        if let Some(current) = current.filter(|c| *c >= at) {
            at = current.just_after(SERVER_NODE);
        }
    }
    apply(
        tx,
        Entity::Task,
        id,
        "interest_id",
        &interest,
        &at,
        (Writer::Server, &Author::server()),
    )?;
    Ok(())
}

/// Checks that ids a field points at exist, and that subtasks stay one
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

    if entity == Entity::Setting && id != model::SETTINGS_ID {
        return Ok(Err(Reject::new(
            "settings_id",
            format!("settings live in one row, id {:?}", model::SETTINGS_ID),
        )));
    }

    if entity == Entity::Checkin {
        if let Some(v) = value.as_str() {
            if !checkin_id_fits(id, field, v) {
                return Ok(Err(Reject::new(
                    "checkin_id",
                    "a check-in's id is <habit id>_<yyyymmdd>, matching its habit_id and date",
                )));
            }
        }
    }

    if let (Some(to), Some(ref_id)) = (model::reference(entity, field), value.as_str()) {
        if !exists(to.table(), ref_id)? {
            return Ok(missing(to.as_str(), ref_id));
        }
    }

    // A project or an interest has one canvas, named after it, so devices
    // that make it apart make the same row.
    if entity == Entity::Canvas && matches!(field, "project_id" | "interest_id") {
        if let Some(home) = value.as_str() {
            if id != canvas_id(home) {
                return Ok(Err(Reject::new(
                    "canvas_id",
                    "a canvas's id is canvas_<its project's or interest's id>",
                )));
            }
        }
    }

    // A link joins two different tasks.
    if entity == Entity::Link && matches!(field, "from_id" | "to_id") {
        let other = if field == "from_id" {
            "to_id"
        } else {
            "from_id"
        };
        let other_end: Option<String> = tx
            .query_row(
                &format!("SELECT {other} FROM links WHERE id = ?1"),
                [id],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        if other_end
            .as_deref()
            .is_some_and(|o| Some(o) == value.as_str())
        {
            return Ok(Err(Reject::new(
                "self_link",
                "a link joins two different tasks",
            )));
        }
        // Its id comes from its two tasks, so they're set once: two devices
        // that make the same link write the same ends, and a link to other
        // tasks is another link.
        let this_end: Option<String> = tx
            .query_row(
                &format!("SELECT {field} FROM links WHERE id = ?1"),
                [id],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        if this_end.is_some_and(|e| Some(e.as_str()) != value.as_str()) {
            return Ok(Err(Reject::new(
                "link_ends",
                "a link's tasks are set when it's made; remove it and make another",
            )));
        }
    }

    // A task in a project belongs to its project's interest and can't name
    // its own (src/interests.rs).
    if entity == Entity::Task && field == "interest_id" && !value.is_null() {
        let in_project: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM tasks t JOIN projects p ON p.id = t.project_id
             WHERE t.id = ?1 AND p.deleted = 0)",
            [id],
            |r| r.get(0),
        )?;
        if in_project {
            return Ok(Err(Reject::new(
                "interest_follows_project",
                "a task in a project takes its project's interest; change the project's \
                 interest or move the task out of the project",
            )));
        }
    }

    if entity == Entity::Task && field == "labels" {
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

    // Agents are scoped by space key, so two live spaces with one key
    // would let an agent for one see the other.
    if entity == Entity::Space && matches!(field, "key" | "deleted") {
        let key: Option<String> = match field {
            "key" => value.as_str().map(str::to_owned),
            _ if value == &Value::Bool(false) => tx
                .query_row("SELECT key FROM spaces WHERE id = ?1", [id], |r| r.get(0))
                .optional()?
                .flatten(),
            _ => None,
        };
        if let Some(key) = key {
            let taken: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM spaces
                 WHERE upper(key) = upper(?1) AND id <> ?2 AND deleted = 0)",
                [key.as_str(), id],
                |r| r.get(0),
            )?;
            if taken {
                return Ok(Err(Reject::new(
                    "key_taken",
                    format!("another space already uses the key {key:?}"),
                )));
            }
        }
    }

    // A space's key is the start of its tasks' ids (GAR-12), so it stays
    // put once the space has tasks. Remove this check to let keys change;
    // old ids would then stop finding their tasks.
    if entity == Entity::Space && field == "key" {
        if let Some(key) = value.as_str() {
            let locked: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM spaces s JOIN tasks t ON t.space_id = s.id
                 WHERE s.id = ?1 AND s.key IS NOT ?2 AND t.deleted = 0)",
                [id, key],
                |r| r.get(0),
            )?;
            if locked {
                return Ok(Err(Reject::new(
                    "key_locked",
                    "the space has tasks whose ids use its key, so the key can't change",
                )));
            }
        }
    }

    // A note stands on its own: it is never a subtask and never holds any.
    let is_note = |task: &str| -> rusqlite::Result<bool> {
        tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM tasks WHERE id = ?1 AND kind = 'note')",
            [task],
            |r| r.get(0),
        )
    };
    let note_subtask = |msg: &str| Ok(Err(Reject::new("note_subtask", msg)));
    if entity == Entity::Task && field == "kind" && value.as_str() == Some("note") {
        let (has_parent, has_children): (bool, bool) = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM tasks WHERE id = ?1 AND parent_id IS NOT NULL),
                    EXISTS (SELECT 1 FROM tasks WHERE parent_id = ?1 AND deleted = 0)",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if has_parent {
            return note_subtask("a subtask can't be a note; move it out of its parent first");
        }
        if has_children {
            return note_subtask("a task with subtasks can't be a note");
        }
        let timed: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM timeentries
             WHERE task_id = ?1 AND ended_at IS NULL AND deleted = 0)",
            [id],
            |r| r.get(0),
        )?;
        if timed {
            return Ok(Err(Reject::new(
                "note_timer",
                "this task's timer is running; stop it before making it a note",
            )));
        }
    }

    // A note isn't work, so it takes no time.
    if entity == Entity::TimeEntry && field == "task_id" {
        if let Some(task) = value.as_str() {
            if is_note(task)? {
                return Ok(Err(Reject::new("note_timer", "a note takes no timer")));
            }
        }
    }

    if entity == Entity::Task && field == "parent_id" {
        if let Some(parent) = value.as_str() {
            if is_note(id)? {
                return note_subtask("a note can't be a subtask");
            }
            if is_note(parent)? {
                return note_subtask("a note can't hold subtasks");
            }
            let depth = |msg: &str| Ok(Err(Reject::new("subtask_depth", msg)));
            if parent == id {
                return depth("a task can't be its own parent");
            }
            let grandparent: Option<String> =
                tx.query_row("SELECT parent_id FROM tasks WHERE id = ?1", [parent], |r| {
                    r.get(0)
                })?;
            if grandparent.is_some() {
                return depth("the parent is itself a subtask; subtasks go one level deep");
            }
            let has_children: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM tasks WHERE parent_id = ?1 AND deleted = 0)",
                [id],
                |r| r.get(0),
            )?;
            if has_children {
                return depth("this task has subtasks, so it can't become one");
            }
        }
    }
    Ok(Ok(()))
}

/// The id of a project's or an interest's canvas: `canvas_<its id>`.
pub fn canvas_id(home_id: &str) -> String {
    format!("canvas_{home_id}")
}

/// The id of a task's place on a canvas, worked out like a link's, so a
/// task placed on two devices has one place.
pub fn placement_id(canvas_id: &str, task_id: &str) -> String {
    stable_id("place", &format!("{canvas_id}|{task_id}"))
}

/// The id of a habit's check-in on a day: `<habit id>_<yyyymmdd>`.
pub fn checkin_id(habit_id: &str, date: &str) -> String {
    format!("{habit_id}_{}", date.replace('-', ""))
}

/// Whether a check-in's habit_id or date agrees with its id, so every
/// device names a habit's day the same way and edits to it meet in one row.
fn checkin_id_fits(id: &str, field: &str, value: &str) -> bool {
    let Some((habit, day)) = id.rsplit_once('_') else {
        return false;
    };
    match field {
        "habit_id" => habit == value,
        "date" => day == value.replace('-', ""),
        _ => true,
    }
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
            .map(|c| apply_remote(&tx, &mut clock, &Author::user("me"), client, c, WALL).unwrap())
            .collect();
        tx.commit().unwrap();
        out
    }

    fn title(conn: &Connection, id: &str) -> String {
        conn.query_row("SELECT title FROM tasks WHERE id = ?1", [id], |r| r.get(0))
            .unwrap()
    }

    fn closed_at(conn: &Connection, table: &str, id: &str) -> Option<i64> {
        conn.query_row(
            &format!("SELECT closed_at FROM {table} WHERE id = ?1"),
            [id],
            |r| r.get(0),
        )
        .unwrap()
    }

    #[test]
    fn closing_work_records_when() {
        let mut c = conn();
        for entity in ["task", "project"] {
            let table = if entity == "task" {
                "tasks"
            } else {
                "projects"
            };
            push(
                &mut c,
                "mac",
                &[change(entity, "x", "status", json!("done"), WALL, "mac")],
            );
            assert_eq!(
                closed_at(&c, table, "x"),
                Some(WALL as i64),
                "{entity} done"
            );
            push(
                &mut c,
                "mac",
                &[change(
                    entity,
                    "x",
                    "status",
                    json!("canceled"),
                    WALL + 5,
                    "mac",
                )],
            );
            assert_eq!(
                closed_at(&c, table, "x"),
                Some(WALL as i64),
                "{entity} keeps when it first closed"
            );
            let open = if entity == "task" { "todo" } else { "active" };
            push(
                &mut c,
                "mac",
                &[change(entity, "x", "status", json!(open), WALL + 9, "mac")],
            );
            assert_eq!(closed_at(&c, table, "x"), None, "{entity} reopened");
        }
    }

    fn archived_at(conn: &Connection, table: &str, id: &str) -> Option<i64> {
        conn.query_row(
            &format!("SELECT archived_at FROM {table} WHERE id = ?1"),
            [id],
            |r| r.get(0),
        )
        .unwrap()
    }

    #[test]
    fn reopening_archived_work_brings_it_back() {
        let mut c = conn();
        let at = json!(WALL as i64);
        for (entity, table, open) in [("task", "tasks", "todo"), ("project", "projects", "active")]
        {
            push(
                &mut c,
                "mac",
                &[
                    change(entity, "x", "status", json!("done"), WALL, "mac"),
                    change(entity, "x", "archived_at", at.clone(), WALL + 1, "mac"),
                    change(entity, "x", "status", json!("canceled"), WALL + 2, "mac"),
                ],
            );
            assert!(
                archived_at(&c, table, "x").is_some(),
                "{entity}: closed to closed stays archived"
            );
            push(
                &mut c,
                "mac",
                &[change(entity, "x", "status", json!(open), WALL + 3, "mac")],
            );
            assert_eq!(archived_at(&c, table, "x"), None, "{entity}: reopened");

            // Archived while open: moving it along stays archived.
            push(
                &mut c,
                "mac",
                &[change(
                    entity,
                    "x",
                    "archived_at",
                    at.clone(),
                    WALL + 4,
                    "mac",
                )],
            );
            let next = if entity == "task" {
                "in_progress"
            } else {
                "paused"
            };
            push(
                &mut c,
                "mac",
                &[change(entity, "x", "status", json!(next), WALL + 5, "mac")],
            );
            assert!(
                archived_at(&c, table, "x").is_some(),
                "{entity}: open to open stays archived"
            );
        }
    }

    #[test]
    fn an_archive_newer_than_the_reopen_wins() {
        let mut c = conn();
        push(
            &mut c,
            "mac",
            &[
                change("task", "x", "status", json!("done"), WALL, "mac"),
                change(
                    "task",
                    "x",
                    "archived_at",
                    json!(WALL as i64),
                    WALL + 10,
                    "mac",
                ),
            ],
        );
        // The phone reopened it, offline, before the mac archived it.
        push(
            &mut c,
            "phone",
            &[change(
                "task",
                "x",
                "status",
                json!("todo"),
                WALL + 5,
                "phone",
            )],
        );
        let status: String = c
            .query_row("SELECT status FROM tasks WHERE id = 'x'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(status, "todo");
        assert!(
            archived_at(&c, "tasks", "x").is_some(),
            "the archive came after the reopen"
        );
    }

    #[test]
    fn newer_value_wins_older_is_stale() {
        let mut c = conn();
        let out = push(
            &mut c,
            "mac",
            &[
                change("task", "i1", "title", json!("first"), WALL, "mac"),
                change("task", "i1", "title", json!("second"), WALL + 5, "mac"),
                change("task", "i1", "title", json!("late"), WALL + 1, "mac"),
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
                "task",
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
                "task",
                "i1",
                "status",
                json!("done"),
                WALL - 50,
                "phone",
            )],
        );
        let (t, s, done): (String, String, Option<i64>) = c
            .query_row("SELECT title, status, completed_at FROM tasks", [], |r| {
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
                change("task", "bad id", "title", json!("x"), WALL, "mac"),
                change("task", "i1", "title", json!("x"), WALL, "phone"),
                change(
                    "task",
                    "i1",
                    "title",
                    json!("x"),
                    WALL + MAX_CLOCK_LEAD_MS + 1,
                    "mac",
                ),
                change("task", "i1", "number", json!(3), WALL, "mac"),
                change("task", "i1", "priority", json!(9), WALL, "mac"),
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
            .query_row("SELECT count(*) FROM tasks", [], |r| r.get(0))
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

    /// The tasks and projects as devices would see them, without the
    /// numbers the server hands out in arrival order.
    fn state(c: &Connection) -> Vec<String> {
        let mut stmt = c
            .prepare(
                "SELECT json_array(id, space_id, project_id, parent_id, title, status, priority,
                        labels, interest_id, kind, completed_at, deleted)
                 FROM tasks ORDER BY id",
            )
            .unwrap();
        let mut out: Vec<String> = stmt
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let mut stmt = c
            .prepare("SELECT json_array(id, interest_id, status) FROM projects ORDER BY id")
            .unwrap();
        out.extend(
            stmt.query_map([], |r| r.get::<_, String>(0))
                .unwrap()
                .map(Result::unwrap),
        );
        out
    }

    #[test]
    fn the_same_changes_in_any_order_end_the_same() {
        let base = [
            change("space", "w", "name", json!("Work"), WALL, "mac"),
            change("interest", "k", "name", json!("Kernels"), WALL, "mac"),
            change("interest", "k2", "name", json!("RL"), WALL, "mac"),
            change("project", "p1", "space_id", json!("w"), WALL, "mac"),
            change("label", "l1", "name", json!("bug"), WALL, "mac"),
            change("task", "t1", "space_id", json!("w"), WALL, "mac"),
            change("task", "t2", "space_id", json!("w"), WALL, "mac"),
            change("task", "t3", "space_id", json!("w"), WALL, "mac"),
        ];
        // Two devices' edits, some to the same fields, some that depend on
        // each other (a task moved into a project while the other device
        // gives it an interest of its own).
        let edits = [
            change("task", "t1", "project_id", json!("p1"), WALL + 10, "mac"),
            change("task", "t1", "title", json!("A"), WALL + 11, "mac"),
            change("task", "t2", "parent_id", json!("t1"), WALL + 12, "mac"),
            change("task", "t1", "status", json!("done"), WALL + 13, "mac"),
            change("project", "p1", "interest_id", json!("k"), WALL + 14, "mac"),
            change("task", "t3", "kind", json!("note"), WALL + 15, "mac"),
            change("task", "t2", "labels", json!(["l1"]), WALL + 16, "mac"),
            change("task", "t1", "status", json!("todo"), WALL + 9, "phone"),
            change("task", "t1", "interest_id", json!("k2"), WALL + 20, "phone"),
            change("task", "t1", "title", json!("B"), WALL + 21, "phone"),
            change("task", "t3", "interest_id", json!("k"), WALL + 22, "phone"),
            change("task", "t2", "priority", json!(2), WALL + 23, "phone"),
            change(
                "project",
                "p1",
                "status",
                json!("active"),
                WALL + 24,
                "phone",
            ),
            change("task", "t3", "title", json!("C"), WALL + 5, "phone"),
        ];
        let mut seed: u64 = 7;
        let mut first: Option<Vec<String>> = None;
        for round in 0..40 {
            let mut order: Vec<&Change> = edits.iter().collect();
            if round > 0 {
                // Fisher-Yates with a fixed little generator.
                for i in (1..order.len()).rev() {
                    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                    order.swap(i, (seed >> 33) as usize % (i + 1));
                }
            }
            let mut c = conn();
            push(&mut c, "mac", &base);
            // Each change in its own push, as devices that sync often send them.
            for ch in order {
                let client = ch.hlc.parse::<Hlc>().unwrap().node;
                push(&mut c, &client, std::slice::from_ref(ch));
            }
            let now = state(&c);
            // Every order ends valid: a task in a project has no interest
            // of its own.
            let own: i64 = c
                .query_row(
                    "SELECT count(*) FROM tasks WHERE project_id IS NOT NULL
                     AND interest_id IS NOT NULL",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(own, 0, "round {round}: {now:#?}");
            match &first {
                None => first = Some(now),
                Some(want) => assert_eq!(&now, want, "round {round}"),
            }
        }
        let want = first.unwrap();
        assert!(want[0].contains("\"B\""), "the newest title wins: {want:?}");
    }

    #[test]
    fn references_must_exist() {
        let mut c = conn();
        let out = push(
            &mut c,
            "mac",
            &[
                change("task", "i1", "space_id", json!("s1"), WALL, "mac"),
                change("space", "s1", "name", json!("Work"), WALL, "mac"),
                change("task", "i1", "space_id", json!("s1"), WALL + 1, "mac"),
                change("task", "i1", "project_id", json!("p1"), WALL, "mac"),
                change("task", "i1", "labels", json!(["l1"]), WALL, "mac"),
                change("label", "l1", "name", json!("bug"), WALL, "mac"),
                change("task", "i1", "labels", json!(["l1"]), WALL + 1, "mac"),
                change("task", "i1", "project_id", json!(null), WALL, "mac"),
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
    fn interests_hold_projects_tasks_and_habits() {
        let mut c = conn();
        let out = push(
            &mut c,
            "mac",
            &[
                change("space", "w", "key", json!("WRK"), WALL, "mac"),
                change("task", "t", "interest_id", json!("rl"), WALL, "mac"),
                change("interest", "rl", "name", json!("RL"), WALL, "mac"),
                change("interest", "rl", "state", json!("active"), WALL, "mac"),
                change("project", "p", "space_id", json!("w"), WALL, "mac"),
                change("project", "p", "interest_id", json!("rl"), WALL, "mac"),
                change("habit", "h", "space_id", json!("w"), WALL, "mac"),
                change("habit", "h", "interest_id", json!("rl"), WALL, "mac"),
                change("task", "t", "space_id", json!("w"), WALL, "mac"),
                change("task", "t", "interest_id", json!("rl"), WALL + 1, "mac"),
                change("task", "t", "interest_id", json!(null), WALL + 2, "mac"),
            ],
        );
        assert_eq!(
            codes(out),
            [
                "ok",
                "missing_reference",
                "ok",
                "ok",
                "ok",
                "ok",
                "ok",
                "ok",
                "ok",
                "ok",
                "ok"
            ]
        );
        let state: String = c
            .query_row("SELECT state FROM interests WHERE id = 'rl'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(state, "active");
        let linked: i64 = c
            .query_row(
                "SELECT (SELECT count(*) FROM projects WHERE interest_id = 'rl')
                      + (SELECT count(*) FROM habits WHERE interest_id = 'rl')
                      + (SELECT count(*) FROM tasks WHERE interest_id = 'rl')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(linked, 2, "the task was unlinked again");
    }

    #[test]
    fn a_task_in_a_project_takes_the_projects_interest() {
        let mut c = conn();
        push(
            &mut c,
            "mac",
            &[
                change("interest", "rl", "name", json!("RL"), WALL, "mac"),
                change("project", "p", "name", json!("PPO"), WALL, "mac"),
                change("project", "gone", "deleted", json!(true), WALL, "mac"),
                change("task", "t", "project_id", json!("p"), WALL, "mac"),
                change("task", "u", "project_id", json!("gone"), WALL, "mac"),
            ],
        );
        let out = push(
            &mut c,
            "mac",
            &[
                change("task", "t", "interest_id", json!("rl"), WALL + 1, "mac"),
                change("task", "t", "interest_id", json!(null), WALL + 2, "mac"),
                change("task", "u", "interest_id", json!("rl"), WALL + 1, "mac"),
                change("task", "t", "project_id", json!(null), WALL + 3, "mac"),
                change("task", "t", "interest_id", json!("rl"), WALL + 4, "mac"),
            ],
        );
        assert_eq!(
            codes(out),
            ["interest_follows_project", "ok", "ok", "ok", "ok"],
            "a deleted project holds nothing, and out of a project it may have one"
        );
    }

    #[test]
    fn moving_a_task_into_or_out_of_a_project_sets_its_interest() {
        let mut c = conn();
        push(
            &mut c,
            "mac",
            &[
                change("interest", "rl", "name", json!("RL"), WALL, "mac"),
                change("interest", "k", "name", json!("Kernels"), WALL, "mac"),
                change("project", "p", "interest_id", json!("rl"), WALL, "mac"),
                change("project", "bare", "name", json!("Bare"), WALL, "mac"),
                change("task", "t", "interest_id", json!("k"), WALL, "mac"),
                change("task", "u", "title", json!("u"), WALL, "mac"),
            ],
        );
        let interest = |c: &Connection, id: &str| -> Option<String> {
            c.query_row("SELECT interest_id FROM tasks WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .unwrap()
        };
        // Into a project: its own interest goes.
        push(
            &mut c,
            "mac",
            &[change(
                "task",
                "t",
                "project_id",
                json!("p"),
                WALL + 1,
                "mac",
            )],
        );
        assert_eq!(interest(&c, "t"), None);
        // Out again: it keeps the project's.
        push(
            &mut c,
            "mac",
            &[change(
                "task",
                "t",
                "project_id",
                json!(null),
                WALL + 2,
                "mac",
            )],
        );
        assert_eq!(interest(&c, "t").as_deref(), Some("rl"));
        // Out, then given another in the same push: that one wins.
        let out = push(
            &mut c,
            "phone",
            &[
                change("task", "u", "project_id", json!("p"), WALL + 3, "phone"),
                change("task", "u", "project_id", json!(null), WALL + 4, "phone"),
                change("task", "u", "interest_id", json!("k"), WALL + 5, "phone"),
            ],
        );
        assert_eq!(codes(out), ["ok", "ok", "ok"]);
        assert_eq!(interest(&c, "u").as_deref(), Some("k"));
        // A project with no interest leaves it with none.
        push(
            &mut c,
            "mac",
            &[change(
                "task",
                "t",
                "project_id",
                json!("bare"),
                WALL + 6,
                "mac",
            )],
        );
        push(
            &mut c,
            "mac",
            &[change(
                "task",
                "t",
                "project_id",
                json!(null),
                WALL + 7,
                "mac",
            )],
        );
        assert_eq!(interest(&c, "t"), None);
        // Every device hears of it.
        let by_server: i64 = c
            .query_row(
                "SELECT count(*) FROM changes WHERE entity = 'task' AND entity_id = 't'
                 AND field = 'interest_id' AND client_id = 'server'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(by_server, 1);
    }

    #[test]
    fn a_move_into_a_project_drops_an_interest_set_after_it() {
        let mut c = conn();
        push(
            &mut c,
            "mac",
            &[
                change("interest", "k", "name", json!("Kernels"), WALL, "mac"),
                change("project", "p", "name", json!("PPO"), WALL, "mac"),
                change("task", "t", "title", json!("t"), WALL, "mac"),
            ],
        );
        // The phone gives the task an interest after the mac moved it into
        // a project, but the phone's push lands first.
        let out = push(
            &mut c,
            "phone",
            &[change(
                "task",
                "t",
                "interest_id",
                json!("k"),
                WALL + 20,
                "phone",
            )],
        );
        assert_eq!(codes(out), ["ok"]);
        let out = push(
            &mut c,
            "mac",
            &[change(
                "task",
                "t",
                "project_id",
                json!("p"),
                WALL + 10,
                "mac",
            )],
        );
        assert_eq!(codes(out), ["ok"]);
        let (project, interest): (Option<String>, Option<String>) = c
            .query_row(
                "SELECT project_id, interest_id FROM tasks WHERE id = 't'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(project.as_deref(), Some("p"));
        assert_eq!(interest, None, "a task in a project keeps no interest");
        // Devices learn the drop: it sorts after the phone's set.
        let hlc: String = c
            .query_row(
                "SELECT hlc FROM changes WHERE entity = 'task' AND entity_id = 't'
                 AND field = 'interest_id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let phone = Hlc {
            ms: WALL + 20,
            counter: 0,
            node: "phone".into(),
        };
        assert!(hlc > phone.to_string(), "{hlc}");
    }

    #[test]
    fn subtasks_go_one_level_deep() {
        let mut c = conn();
        let t = |id: &str| change("task", id, "title", json!(id), WALL, "mac");
        push(&mut c, "mac", &[t("a"), t("b"), t("c"), t("d")]);
        let parent = |id: &str, p: &str, ms| change("task", id, "parent_id", json!(p), ms, "mac");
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
                "subtask_depth",
                "subtask_depth",
                "subtask_depth",
                "ok"
            ]
        );
    }

    #[test]
    fn notes_stay_out_of_subtasks() {
        let mut c = conn();
        let t = |id: &str| change("task", id, "title", json!(id), WALL, "mac");
        let kind = |id: &str, k: &str| change("task", id, "kind", json!(k), WALL + 1, "mac");
        let parent = |id: &str, p: &str| change("task", id, "parent_id", json!(p), WALL + 2, "mac");
        push(&mut c, "mac", &[t("n"), t("a"), t("b"), t("c")]);
        push(&mut c, "mac", &[kind("n", "note"), parent("b", "a")]);
        let out = push(
            &mut c,
            "mac",
            &[
                parent("n", "a"),  // a note under a task
                parent("c", "n"),  // a task under a note
                kind("b", "note"), // a subtask becoming a note
                kind("a", "note"), // a parent becoming a note
                kind("c", "note"), // a plain task becoming a note: fine
            ],
        );
        assert_eq!(
            codes(out),
            [
                "note_subtask",
                "note_subtask",
                "note_subtask",
                "note_subtask",
                "ok"
            ]
        );
    }

    #[test]
    fn notes_take_no_timers() {
        let mut c = conn();
        let t = |id: &str| change("task", id, "title", json!(id), WALL, "mac");
        push(&mut c, "mac", &[t("n"), t("a")]);
        push(
            &mut c,
            "mac",
            &[change("task", "n", "kind", json!("note"), WALL, "mac")],
        );
        let entry =
            |id: &str, task: &str| change("timeentry", id, "task_id", json!(task), WALL, "mac");
        let started = |id: &str| {
            change(
                "timeentry",
                id,
                "started_at",
                json!(WALL as i64),
                WALL,
                "mac",
            )
        };
        let out = push(
            &mut c,
            "mac",
            &[entry("e1", "n"), entry("e2", "a"), started("e2")],
        );
        assert_eq!(codes(out), ["note_timer", "ok", "ok"]);
        let out = push(
            &mut c,
            "mac",
            &[change("task", "a", "kind", json!("note"), WALL + 1, "mac")],
        );
        assert_eq!(codes(out), ["note_timer"]);
    }

    #[test]
    fn new_tasks_get_numbers_once() {
        let mut c = conn();
        push(
            &mut c,
            "mac",
            &[
                change("space", "w", "key", json!("WRK"), WALL, "mac"),
                change("space", "p", "key", json!("PER"), WALL, "mac"),
                change("task", "a", "title", json!("a"), WALL, "mac"),
                change("task", "a", "space_id", json!("w"), WALL, "mac"),
                change("task", "a", "status", json!("done"), WALL, "mac"),
                change("task", "b", "space_id", json!("w"), WALL, "mac"),
                change("task", "c", "space_id", json!("p"), WALL, "mac"),
            ],
        );
        assert_eq!(
            numbers(&c),
            [("a", Some(1)), ("b", Some(2)), ("c", Some(1))]
        );
        let logged: String = c
            .query_row(
                "SELECT client_id FROM changes WHERE entity_id = 'b' AND field = 'number'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(logged, SERVER_NODE, "devices learn the number through sync");
    }

    #[test]
    fn tasks_without_a_space_wait_for_a_number() {
        let mut c = conn();
        push(
            &mut c,
            "mac",
            &[
                change("space", "w", "key", json!("WRK"), WALL, "mac"),
                change("task", "a", "title", json!("a"), WALL, "mac"),
            ],
        );
        assert_eq!(numbers(&c), [("a", None)]);
        push(
            &mut c,
            "mac",
            &[change("task", "a", "space_id", json!("w"), WALL + 1, "mac")],
        );
        assert_eq!(numbers(&c), [("a", Some(1))]);
    }

    #[test]
    fn moving_a_task_gives_it_the_next_number_in_the_new_space() {
        let mut c = conn();
        push(
            &mut c,
            "mac",
            &[
                change("space", "w", "key", json!("WRK"), WALL, "mac"),
                change("space", "p", "key", json!("PER"), WALL, "mac"),
                change("task", "a", "space_id", json!("w"), WALL, "mac"),
                change("task", "b", "space_id", json!("w"), WALL, "mac"),
                change("task", "c", "space_id", json!("p"), WALL, "mac"),
                change("task", "d", "space_id", json!("p"), WALL, "mac"),
                change("task", "d", "deleted", json!(true), WALL, "mac"),
            ],
        );
        // b is WRK-2 and PER-2 exists (deleted), so a clash would fail here.
        push(
            &mut c,
            "mac",
            &[change("task", "b", "space_id", json!("p"), WALL + 1, "mac")],
        );
        assert_eq!(
            numbers(&c),
            [
                ("a", Some(1)),
                ("b", Some(3)),
                ("c", Some(1)),
                ("d", Some(2))
            ],
            "deleted tasks keep their numbers"
        );
        let former: Vec<(String, i64, String)> = c
            .prepare("SELECT space_id, number, task_id FROM task_former_ids")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(former, [("w".into(), 2, "b".into())], "WRK-2 is kept");
        // Setting the same space again keeps the number.
        push(
            &mut c,
            "mac",
            &[change("task", "b", "space_id", json!("p"), WALL + 2, "mac")],
        );
        assert_eq!(numbers(&c)[1], ("b", Some(3)));
        // A new Work task doesn't reuse WRK-2, which b had before it moved.
        push(
            &mut c,
            "mac",
            &[change("task", "e", "space_id", json!("w"), WALL + 3, "mac")],
        );
        assert_eq!(numbers(&c)[4], ("e", Some(3)));
    }

    fn numbers(c: &Connection) -> Vec<(&'static str, Option<i64>)> {
        c.prepare("SELECT id, number FROM tasks ORDER BY id")
            .unwrap()
            .query_map([], |r| {
                let id: String = r.get(0)?;
                Ok((&*id.leak(), r.get(1)?))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    #[tokio::test]
    async fn engine_clock_starts_past_stored_changes() {
        let db = Db::open_in_memory().unwrap();
        let engine = Engine::open(db.clone()).await.unwrap();
        let out = engine
            .push(
                Author::user("me"),
                "mac".into(),
                vec![change(
                    "task",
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
            .write(Author::user("me"), |w| {
                w.set(Entity::Task, "i1", "title", json!("server edit"))?;
                Ok(())
            })
            .await
            .unwrap();
        let t = reopened.db.call(|c| Ok(title(c, "i1"))).await.unwrap();
        assert_eq!(t, "server edit", "server's later write beats the device's");
    }

    #[test]
    fn checkins_are_named_by_habit_and_day() {
        let mut c = conn();
        let ok = push(
            &mut c,
            "mac",
            &[
                change("space", "p", "key", json!("PER"), WALL, "mac"),
                change("habit", "h", "space_id", json!("p"), WALL, "mac"),
                change("checkin", "h_20261206", "habit_id", json!("h"), WALL, "mac"),
                change(
                    "checkin",
                    "h_20261206",
                    "date",
                    json!("2026-12-06"),
                    WALL,
                    "mac",
                ),
                change("checkin", "h_20261206", "count", json!(1), WALL, "mac"),
            ],
        );
        assert!(ok.iter().all(|o| *o == Outcome::Accepted), "{ok:?}");

        let bad = push(
            &mut c,
            "mac",
            &[
                change(
                    "checkin",
                    "h_20261207",
                    "date",
                    json!("2026-12-06"),
                    WALL,
                    "mac",
                ),
                change("checkin", "x_20261206", "habit_id", json!("h"), WALL, "mac"),
                change(
                    "checkin",
                    "nounderscore",
                    "habit_id",
                    json!("h"),
                    WALL,
                    "mac",
                ),
                change("checkin", "g_20261206", "habit_id", json!("g"), WALL, "mac"),
            ],
        );
        assert_eq!(
            codes(bad),
            [
                "checkin_id",
                "checkin_id",
                "checkin_id",
                "missing_reference"
            ]
        );
        assert_eq!(checkin_id("h", "2026-12-06"), "h_20261206");
    }

    #[test]
    fn settings_live_in_one_row() {
        let mut c = conn();
        let out = push(
            &mut c,
            "mac",
            &[
                change("setting", "me", "evening_at", json!("21:00"), WALL, "mac"),
                change(
                    "setting",
                    "other",
                    "evening_at",
                    json!("21:00"),
                    WALL,
                    "mac",
                ),
                change(
                    "setting",
                    "me",
                    "evening_at",
                    json!("25:00"),
                    WALL + 1,
                    "mac",
                ),
            ],
        );
        assert_eq!(codes(out), ["ok", "settings_id", "invalid_value"]);
        let at: Option<String> = c
            .query_row("SELECT evening_at FROM settings WHERE id = 'me'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(at.as_deref(), Some("21:00"));
    }

    #[test]
    fn checklist_items_belong_to_tasks() {
        let mut c = conn();
        let ok = push(
            &mut c,
            "mac",
            &[
                change("space", "p", "key", json!("PER"), WALL, "mac"),
                change("task", "i", "space_id", json!("p"), WALL, "mac"),
                change("checkitem", "k", "task_id", json!("i"), WALL, "mac"),
                change("checkitem", "k", "text", json!("Eggs"), WALL, "mac"),
                change("checkitem", "k", "done", json!(true), WALL, "mac"),
            ],
        );
        assert!(ok.iter().all(|o| *o == Outcome::Accepted), "{ok:?}");
        let (text, done): (String, bool) = c
            .query_row(
                "SELECT text, done FROM checkitems WHERE id = 'k'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((text.as_str(), done), ("Eggs", true));

        let bad = push(
            &mut c,
            "mac",
            &[change(
                "checkitem",
                "j",
                "task_id",
                json!("nope"),
                WALL,
                "mac",
            )],
        );
        assert_eq!(codes(bad), ["missing_reference"]);
    }

    #[test]
    fn links_join_two_tasks() {
        let mut c = conn();
        let ok = push(
            &mut c,
            "mac",
            &[
                change("space", "p", "key", json!("PER"), WALL, "mac"),
                change("task", "a", "space_id", json!("p"), WALL, "mac"),
                change("task", "b", "space_id", json!("p"), WALL, "mac"),
                change("task", "c", "space_id", json!("p"), WALL, "mac"),
                change("link", "l", "from_id", json!("a"), WALL, "mac"),
                change("link", "l", "to_id", json!("b"), WALL, "mac"),
                change("link", "l", "kind", json!("blocks"), WALL, "mac"),
            ],
        );
        assert!(ok.iter().all(|o| *o == Outcome::Accepted), "{ok:?}");
        let row: (String, String, String) = c
            .query_row(
                "SELECT from_id, to_id, kind FROM links WHERE id = 'l'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(row, ("a".into(), "b".into(), "blocks".into()));

        let bad = push(
            &mut c,
            "mac",
            &[
                change("link", "l", "to_id", json!("a"), WALL + 1, "mac"),
                change("link", "m", "to_id", json!("b"), WALL + 1, "mac"),
                change("link", "m", "from_id", json!("b"), WALL + 1, "mac"),
                change("link", "n", "from_id", json!("nope"), WALL + 1, "mac"),
            ],
        );
        assert_eq!(
            codes(bad),
            ["self_link", "ok", "self_link", "missing_reference"]
        );
        let moved = push(
            &mut c,
            "mac",
            &[
                change("link", "l", "to_id", json!("c"), WALL + 2, "mac"),
                change("link", "l", "to_id", json!("b"), WALL + 2, "mac"),
            ],
        );
        assert_eq!(codes(moved), ["link_ends", "ok"]);
    }

    #[test]
    fn a_task_has_one_place_on_a_canvas() {
        let id = placement_id("canvas_k", "a");
        assert_eq!(id, placement_id("canvas_k", "a"));
        assert!(id.starts_with("place_") && model::valid_id(&id), "{id}");
        assert_ne!(id, placement_id("canvas_k", "b"));
        assert_ne!(id, placement_id("canvas_j", "a"));
    }

    #[test]
    fn canvases_are_named_after_their_home_and_hold_placements() {
        let mut c = conn();
        let ok = push(
            &mut c,
            "mac",
            &[
                change("space", "p", "key", json!("PER"), WALL, "mac"),
                change("project", "k", "space_id", json!("p"), WALL, "mac"),
                change("task", "a", "space_id", json!("p"), WALL, "mac"),
                change("canvas", "canvas_k", "project_id", json!("k"), WALL, "mac"),
                change(
                    "placement",
                    "x",
                    "canvas_id",
                    json!("canvas_k"),
                    WALL,
                    "mac",
                ),
                change("placement", "x", "task_id", json!("a"), WALL, "mac"),
                change("placement", "x", "rect", json!("24,52,232,96"), WALL, "mac"),
            ],
        );
        assert!(ok.iter().all(|o| *o == Outcome::Accepted), "{ok:?}");
        let rect: String = c
            .query_row("SELECT rect FROM placements WHERE id = 'x'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(rect, "24,52,232,96");

        let bad = push(
            &mut c,
            "mac",
            &[
                change("canvas", "mine", "project_id", json!("k"), WALL + 1, "mac"),
                change(
                    "canvas",
                    "canvas_rl",
                    "interest_id",
                    json!("rl"),
                    WALL + 1,
                    "mac",
                ),
                change(
                    "placement",
                    "y",
                    "canvas_id",
                    json!("canvas_nope"),
                    WALL + 1,
                    "mac",
                ),
            ],
        );
        assert_eq!(
            codes(bad),
            ["canvas_id", "missing_reference", "missing_reference"]
        );
    }

    #[test]
    fn frames_sit_on_a_canvas() {
        let mut c = conn();
        let ok = push(
            &mut c,
            "mac",
            &[
                change("space", "p", "key", json!("PER"), WALL, "mac"),
                change("project", "k", "space_id", json!("p"), WALL, "mac"),
                change("canvas", "canvas_k", "project_id", json!("k"), WALL, "mac"),
                change("frame", "f", "canvas_id", json!("canvas_k"), WALL, "mac"),
                change("frame", "f", "name", json!("Done"), WALL, "mac"),
                change("frame", "f", "lane", json!("done"), WALL, "mac"),
                change("frame", "f", "rect", json!("608,300,280,176"), WALL, "mac"),
            ],
        );
        assert!(ok.iter().all(|o| *o == Outcome::Accepted), "{ok:?}");
        let bad = push(
            &mut c,
            "mac",
            &[change(
                "frame",
                "g",
                "canvas_id",
                json!("canvas_nope"),
                WALL + 1,
                "mac",
            )],
        );
        assert_eq!(codes(bad), ["missing_reference"]);
    }

    #[test]
    fn old_notes_from_a_device_are_turned_away() {
        // A device still on 0.2.0 may hold old notes in its outbox. They're
        // turned away, so the device drops them and its other changes go on.
        let mut c = conn();
        let out = push(
            &mut c,
            "mac",
            &[
                change("space", "p", "key", json!("PER"), WALL, "mac"),
                change("note", "n", "text", json!("Donut tutorial"), WALL, "mac"),
                change("space", "p", "name", json!("Personal"), WALL, "mac"),
            ],
        );
        assert_eq!(codes(out), ["ok", "unknown_entity", "ok"]);
    }

    fn settle(c: &mut Connection) {
        let tx = c.transaction().unwrap();
        settle_timers(&tx, &mut Clock::new(SERVER_NODE), WALL).unwrap();
        tx.commit().unwrap();
    }

    fn timers(c: &Connection) -> Vec<(String, Option<i64>)> {
        c.prepare("SELECT id, ended_at FROM timeentries ORDER BY id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    #[test]
    fn two_live_spaces_cannot_share_a_key() {
        let mut c = conn();
        let out = push(
            &mut c,
            "mac",
            &[
                change("space", "w", "key", json!("WRK"), WALL, "mac"),
                change("space", "p", "key", json!("PER"), WALL, "mac"),
                change("space", "p", "key", json!("WRK"), WALL + 1, "mac"),
                change("space", "w", "deleted", json!(true), WALL + 2, "mac"),
                change("space", "p", "key", json!("WRK"), WALL + 3, "mac"),
                change("space", "w", "deleted", json!(false), WALL + 4, "mac"),
            ],
        );
        assert_eq!(
            codes(out),
            ["ok", "ok", "key_taken", "ok", "ok", "key_taken"],
            "a deleted space frees its key, and can't come back while it's taken"
        );
    }

    #[test]
    fn a_space_keeps_its_key_once_it_has_tasks() {
        let mut c = conn();
        let out = push(
            &mut c,
            "mac",
            &[
                change("space", "g", "key", json!("GAR"), WALL, "mac"),
                change("space", "g", "key", json!("GDN"), WALL + 1, "mac"),
                change("task", "t", "space_id", json!("g"), WALL + 2, "mac"),
                change("space", "g", "key", json!("YRD"), WALL + 3, "mac"),
                change("space", "g", "key", json!("GDN"), WALL + 4, "mac"),
                change("task", "t", "deleted", json!(true), WALL + 5, "mac"),
                change("space", "g", "key", json!("YRD"), WALL + 6, "mac"),
            ],
        );
        assert_eq!(
            codes(out),
            ["ok", "ok", "ok", "key_locked", "ok", "ok", "ok"],
            "free to change with no tasks, the same key again is fine, and deleting the tasks frees it"
        );
    }

    #[test]
    fn time_entries_belong_to_tasks() {
        let mut c = conn();
        let out = push(
            &mut c,
            "mac",
            &[
                change("task", "i", "title", json!("Write"), WALL, "mac"),
                change("timeentry", "t", "task_id", json!("i"), WALL, "mac"),
                change("timeentry", "t", "started_at", json!(WALL), WALL, "mac"),
                change("timeentry", "u", "task_id", json!("nope"), WALL, "mac"),
            ],
        );
        assert_eq!(codes(out), ["ok", "ok", "ok", "missing_reference"]);
    }

    #[test]
    fn time_entries_cannot_start_or_end_in_the_future() {
        let mut c = conn();
        let later = WALL + 6 * 60 * 1000;
        let out = push(
            &mut c,
            "mac",
            &[
                change("task", "i", "title", json!("Write"), WALL, "mac"),
                change("timeentry", "t", "task_id", json!("i"), WALL, "mac"),
                change("timeentry", "t", "started_at", json!(later), WALL, "mac"),
                change(
                    "timeentry",
                    "t",
                    "started_at",
                    json!(WALL + 60_000),
                    WALL + 1,
                    "mac",
                ),
                change("timeentry", "t", "ended_at", json!(later), WALL + 2, "mac"),
            ],
        );
        assert_eq!(
            codes(out),
            ["ok", "ok", "invalid_time", "ok", "invalid_time"]
        );
    }

    fn live(c: &Connection) -> Vec<(String, Option<i64>)> {
        c.prepare("SELECT id, ended_at FROM timeentries WHERE deleted = 0 ORDER BY id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    #[test]
    fn timers_on_different_tasks_all_keep_running() {
        let mut c = conn();
        let start = |id: &str, task: &str, at: u64, node: &str| {
            vec![
                change("task", task, "title", json!("x"), WALL, node),
                change("timeentry", id, "task_id", json!(task), at, node),
                change("timeentry", id, "started_at", json!(at), at, node),
            ]
        };
        push(&mut c, "mac", &start("on_i", "i", WALL, "mac"));
        push(
            &mut c,
            "phone",
            &start("on_j", "j", WALL - 3_600_000, "phone"),
        );
        settle(&mut c);
        assert_eq!(timers(&c), [("on_i".into(), None), ("on_j".into(), None)]);
    }

    #[test]
    fn the_first_timer_on_a_task_keeps_running() {
        let mut c = conn();
        let start = |id: &str, at: u64, node: &str| {
            vec![
                change("task", "i", "title", json!("x"), WALL, node),
                change("timeentry", id, "task_id", json!("i"), at, node),
                change("timeentry", id, "started_at", json!(at), at, node),
            ]
        };
        // The phone started one an hour ago while offline, the Mac one now,
        // on the same task.
        push(&mut c, "mac", &start("mac1", WALL, "mac"));
        push(&mut c, "phone", &start("phone1", WALL - 3_600_000, "phone"));
        settle(&mut c);
        assert_eq!(
            live(&c),
            [("phone1".into(), None)],
            "the later one goes, so the hour isn't counted twice"
        );
        let by: String = c
            .query_row(
                "SELECT client_id FROM changes WHERE entity_id = 'mac1' AND field = 'deleted'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(by, SERVER_NODE, "devices learn it through sync");

        // A deleted or stopped entry doesn't count as running.
        push(
            &mut c,
            "phone",
            &[change(
                "timeentry",
                "phone1",
                "ended_at",
                json!(WALL),
                WALL + 1,
                "phone",
            )],
        );
        push(&mut c, "mac", &start("mac2", WALL + 10, "mac"));
        settle(&mut c);
        assert_eq!(
            live(&c),
            [("mac2".into(), None), ("phone1".into(), Some(WALL as i64))]
        );
    }

    #[test]
    fn an_entry_added_by_hand_stops_nothing() {
        let mut c = conn();
        push(
            &mut c,
            "mac",
            &[
                change("task", "i", "title", json!("x"), WALL, "mac"),
                change("timeentry", "run", "task_id", json!("i"), WALL, "mac"),
                change("timeentry", "run", "started_at", json!(WALL), WALL, "mac"),
                // Added later for yesterday: end first, then start.
                change("timeentry", "old", "task_id", json!("i"), WALL + 1, "mac"),
                change(
                    "timeentry",
                    "old",
                    "ended_at",
                    json!(WALL - 80_000_000),
                    WALL + 1,
                    "mac",
                ),
                change(
                    "timeentry",
                    "old",
                    "started_at",
                    json!(WALL - 86_400_000),
                    WALL + 1,
                    "mac",
                ),
            ],
        );
        settle(&mut c);
        assert_eq!(
            timers(&c),
            [
                ("old".into(), Some((WALL - 80_000_000) as i64)),
                ("run".into(), None)
            ]
        );
    }

    #[test]
    fn deleting_a_task_stops_its_timer() {
        let mut c = conn();
        let start = |id: &str, task: &str, at: u64| {
            vec![
                change("task", task, "title", json!("x"), WALL, "mac"),
                change("timeentry", id, "task_id", json!(task), WALL, "mac"),
                change("timeentry", id, "started_at", json!(at), WALL, "mac"),
            ]
        };
        // j was timed first, then i, and i was deleted half an hour ago
        // by a device that had been offline.
        let mut changes = start("on_j", "j", WALL - 7_200_000);
        changes.extend(start("on_i", "i", WALL - 3_600_000));
        changes.push(change(
            "task",
            "i",
            "deleted",
            json!(true),
            WALL - 1_800_000,
            "mac",
        ));
        assert!(
            codes(push(&mut c, "mac", &changes))
                .iter()
                .all(|c| *c == "ok")
        );
        settle(&mut c);
        assert_eq!(
            timers(&c),
            [
                ("on_i".into(), Some((WALL - 1_800_000) as i64)),
                ("on_j".into(), None)
            ],
            "the timer on the deleted task stops when it was deleted, so j's keeps running"
        );
    }

    #[tokio::test]
    async fn pushes_and_rest_writes_settle_timers() {
        let engine = Engine::open(Db::open_in_memory().unwrap()).await.unwrap();
        let now = hlc::wall_ms();
        engine
            .push(
                Author::user("me"),
                "mac".into(),
                vec![
                    change("task", "i", "title", json!("x"), now, "mac"),
                    change("timeentry", "a", "task_id", json!("i"), now, "mac"),
                    change("timeentry", "a", "started_at", json!(now), now, "mac"),
                ],
            )
            .await
            .unwrap();
        engine
            .write(Author::user("me"), move |w| {
                w.set(Entity::TimeEntry, "b", "task_id", json!("i"))?;
                w.set(Entity::TimeEntry, "b", "started_at", json!(now as i64 + 5))?;
                Ok(())
            })
            .await
            .unwrap();
        let rows = engine.db.call(|c| Ok(live(c))).await.unwrap();
        assert_eq!(rows, [("a".into(), None)], "a second timer on i goes");
    }

    #[test]
    fn derived_ids_are_stable() {
        // FNV-1a's published values: these must never change, or a retried
        // batch would run twice after an upgrade.
        assert_eq!(super::id_prefix(""), "kcbf29ce484222325");
        assert_eq!(super::id_prefix("a"), "kaf63dc4c8601ec8c");
        assert_eq!(
            super::derived_id("kaf63dc4c8601ec8c", 2),
            "kaf63dc4c8601ec8c-2"
        );
        assert!(crate::model::valid_id(&super::derived_id(
            &super::id_prefix("x"),
            999
        )));
    }

    #[tokio::test]
    async fn previews_and_failed_writes_leave_nothing() {
        let engine = Engine::open(Db::open_in_memory().unwrap()).await.unwrap();
        let count =
            |engine: &Engine| {
                let engine = engine.clone();
                async move {
                    engine
                        .db
                        .call(|c| {
                            Ok(c.query_row("SELECT count(*) FROM changes", [], |r| {
                                r.get::<_, i64>(0)
                            })?)
                        })
                        .await
                        .unwrap()
                }
            };
        let seen = engine.subscribe();
        let title = engine
            .preview(Author::user("me"), |w| {
                w.set(Entity::Task, "i", "title", json!("Draft"))?;
                let t: String =
                    w.tx()
                        .query_row("SELECT title FROM tasks WHERE id = 'i'", [], |r| r.get(0))?;
                Ok(t)
            })
            .await
            .unwrap();
        assert_eq!(title, "Draft", "the preview sees its own write");
        assert_eq!(count(&engine).await, 0, "and then it is gone");
        assert!(!seen.has_changed().unwrap(), "devices aren't told");

        let failed: anyhow::Result<()> = engine
            .write(Author::user("me"), |w| {
                w.set(Entity::Task, "i", "title", json!("First"))?;
                anyhow::bail!("the second step failed")
            })
            .await;
        assert!(failed.is_err());
        assert_eq!(count(&engine).await, 0, "the first step rolled back too");
    }
}
