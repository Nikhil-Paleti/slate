//! The change engine: the one path every write takes.
//!
//! A change sets one field of one row. The engine checks it, keeps it only
//! if its clock beats the field's current clock (last writer wins), records
//! it in the change log and updates the row in its table. Sync pushes from
//! devices and REST writes both come through here, so devices see REST
//! edits and the other way round.

use std::collections::HashSet;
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
                crate::ids::fill_all(&tx, &mut clock, wall)?;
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
                    only: None,
                    ids: None,
                    kept: None,
                    made: HashSet::new(),
                };
                let out = f(&mut w)?;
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

    /// slate itself, for values it fills in (a task's short id).
    pub fn server() -> Self {
        Author::user(SERVER_NODE)
    }
}

/// Writes changes stamped by the server's own clock.
pub struct LocalWriter<'a> {
    tx: &'a Transaction<'a>,
    clock: &'a mut Clock,
    author: &'a Author,
    /// Set by [`LocalWriter::keep_to`].
    only: Option<Vec<String>>,
    /// Set by [`LocalWriter::derive_ids`]: new ids come from this prefix and
    /// a count instead of at random.
    ids: Option<(String, u32)>,
    /// Set by [`LocalWriter::keep_changes`]: each field set since, with its
    /// value before and after.
    kept: Option<Vec<Kept>>,
    /// The rows made since then.
    made: HashSet<(Entity, String)>,
}

/// One field a write changed. A row it made was deleted before.
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    pub entity: Entity,
    pub id: String,
    pub field: String,
    pub was: Value,
    pub now: Value,
}

impl LocalWriter<'_> {
    /// Who this write is by.
    pub fn author(&self) -> &Author {
        self.author
    }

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

    /// Says which spaces the caller may use, for an agent limited to some:
    /// what this write opens besides what it was asked to change stays in
    /// them.
    pub fn keep_to(&mut self, only: Option<Vec<String>>) {
        self.only = only;
    }

    /// The spaces the caller is limited to, if it is.
    pub fn only(&self) -> Option<&[String]> {
        self.only.as_deref()
    }

    /// Makes every later [`LocalWriter::new_id`] in this write follow from
    /// `seed`, so running the same write again makes the same ids.
    pub fn derive_ids(&mut self, seed: &str) {
        self.ids = Some((id_prefix(seed), 0));
    }

    /// Keeps what every later [`LocalWriter::set`] in this write changes,
    /// until [`LocalWriter::kept_changes`] takes it.
    pub fn keep_changes(&mut self) {
        self.kept = Some(Vec::new());
        self.made.clear();
    }

    /// What was changed since [`LocalWriter::keep_changes`], in order.
    pub fn kept_changes(&mut self) -> Vec<Kept> {
        self.kept.take().unwrap_or_default()
    }

    /// A field's value and its clock, or None while nothing has set it.
    pub fn now(
        &self,
        entity: Entity,
        id: &str,
        field: &str,
    ) -> anyhow::Result<Option<(Value, String)>> {
        let found: Option<(String, String)> = self
            .tx
            .prepare_cached(
                "SELECT value, hlc FROM changes WHERE entity = ?1 AND entity_id = ?2 AND field = ?3",
            )?
            .query_row([entity.as_str(), id, field], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        Ok(match found {
            Some((value, hlc)) => Some((serde_json::from_str(&value)?, hlc)),
            None => None,
        })
    }

    /// What a field holds before a change to it: a row that isn't there yet
    /// counts as deleted.
    fn before(&mut self, entity: Entity, id: &str, field: &str) -> anyhow::Result<Value> {
        if !crate::rules::exists(self.tx, entity.table(), id)? {
            self.made.insert((entity, id.to_owned()));
        }
        if let Some((value, _)) = self.now(entity, id, field)? {
            return Ok(value);
        }
        Ok(match field {
            "deleted" => Value::Bool(self.made.contains(&(entity, id.to_owned()))),
            _ => Value::Null,
        })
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
        if short_id_taken(self.tx, entity, id, field, &value)? {
            make_row(self.tx, entity, id, wall as i64)?;
            return crate::ids::fill(self.tx, self.clock, id, wall);
        }
        if self.kept.is_some() {
            let was = self.before(entity, id, field)?;
            let kept = Kept {
                entity,
                id: id.to_owned(),
                field: field.to_owned(),
                was,
                now: value.clone(),
            };
            self.kept.get_or_insert_default().push(kept);
        }
        let stamp = self.clock.tick(wall);
        let who = (Writer::Client, self.author);
        match apply(self.tx, entity, id, field, &value, &stamp, who)? {
            Outcome::Rejected(r) => Err(r.into()),
            Outcome::Accepted if entity == Entity::Task => {
                crate::ids::fill(self.tx, self.clock, id, wall)
            }
            _ => Ok(()),
        }
    }

    /// [`LocalWriter::set`] for a field only the server writes, like a
    /// file's size.
    pub fn set_server(
        &mut self,
        entity: Entity,
        id: &str,
        field: &str,
        value: Value,
    ) -> anyhow::Result<()> {
        let stamp = self.clock.tick(hlc::wall_ms());
        let who = (Writer::Server, self.author);
        match apply(self.tx, entity, id, field, &value, &stamp, who)? {
            Outcome::Rejected(r) => Err(r.into()),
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
    if entity == Entity::File {
        return reject(
            "read_only",
            "a file is sent to /api/v2/files, not through sync".into(),
        );
    }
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
    // A start or end in the future would stretch every report, so devices get the same check as the API.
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
    if short_id_taken(tx, entity, &change.id, &change.field, &change.value)? {
        make_row(tx, entity, &change.id, stamp.ms as i64)?;
        crate::ids::fill(tx, clock, &change.id, wall)?;
        return Ok(Outcome::Accepted);
    }
    let outcome = apply(
        tx,
        entity,
        &change.id,
        &change.field,
        &change.value,
        &stamp,
        (Writer::Client, author),
    )?;
    Ok(outcome)
}

/// Whether a change gives a new task a short id another one has. Two devices
/// can each make the same one while apart: the task whose id got here first
/// keeps it, and the other gets a new one.
fn short_id_taken(
    tx: &Transaction<'_>,
    entity: Entity,
    id: &str,
    field: &str,
    value: &Value,
) -> rusqlite::Result<bool> {
    match value.as_str() {
        Some(short) if entity == Entity::Task && field == "short_id" => {
            Ok(crate::ids::taken(tx, short, id)? && crate::ids::of(tx, id)?.is_none())
        }
        _ => Ok(false),
    }
}

/// Makes the row a change is for, if it's new.
fn make_row(tx: &Transaction<'_>, entity: Entity, id: &str, ms: i64) -> rusqlite::Result<()> {
    tx.execute(
        &format!(
            "INSERT INTO {} (id, created_at, updated_at) VALUES (?1, ?2, ?2)
             ON CONFLICT (id) DO UPDATE SET
                 created_at = min(created_at, excluded.created_at),
                 updated_at = max(updated_at, excluded.updated_at)",
            entity.table()
        ),
        params![id, ms],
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
    (who, author): (Writer, &Author),
) -> anyhow::Result<Outcome> {
    let merged = match (entity, field) {
        (Entity::Task, "labels") => merged_labels(tx, value)?,
        _ => None,
    };
    let value = merged.as_ref().unwrap_or(value);
    // Stamped just after, as slate's own, so the device takes it back.
    let after = merged.is_some().then(|| stamp.just_after(SERVER_NODE));
    let stamp = after.as_ref().unwrap_or(stamp);
    let sql_value = match model::check(entity, field, value, who) {
        Ok(v) => v,
        Err(r) => return Ok(Outcome::Rejected(r)),
    };
    let stamp_text = stamp.to_string();

    let current: Option<(String, String)> = tx
        .query_row(
            "SELECT hlc, value FROM changes WHERE entity = ?1 AND entity_id = ?2 AND field = ?3",
            params![entity.as_str(), id, field],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if current.as_ref().is_some_and(|(hlc, _)| *hlc >= stamp_text) {
        return Ok(Outcome::Stale);
    }
    // A note that gets a status here, not a task on its way in.
    let was_note = entity == Entity::Task
        && field == "status"
        && current.as_ref().is_some_and(|(_, was)| was == "null");
    if let Err(r) = check_references(tx, entity, id, field, value)? {
        return Ok(Outcome::Rejected(r));
    }

    if entity == Entity::Task {
        if who == Writer::Client {
            let old = current.as_ref().map(|(_, value)| value.as_str());
            let new = value.to_string();
            crate::activity::record(tx, id, field, (old, &new), stamp, author)?;
        }
        let first = !tx
            .prepare_cached("SELECT EXISTS (SELECT 1 FROM tasks WHERE id = ?1)")?
            .query_row([id], |r| r.get::<_, bool>(0))?;
        let edit = crate::agent_log::Edit {
            task: id,
            field,
            old: current.map(|(_, value)| value),
            value: value.to_string(),
            first,
        };
        crate::agent_log::record(tx, edit, stamp, author)?;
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
    make_row(tx, entity, id, ms)?;
    // Reopening archived work brings it back, and so does making an archived
    // note a task: an open task hidden in the archive is easy to lose.
    let reopened_archived = matches!(entity, Entity::Task | Entity::Topic)
        && field == "status"
        && is_open(value)
        && tx
            .query_row(
                &format!(
                    "SELECT coalesce(status IN ('done', 'canceled'), ?2) AND archived_at IS NOT NULL
                     FROM {table} WHERE id = ?1"
                ),
                params![id, was_note],
                |r| r.get::<_, bool>(0),
            )
            .optional()?
            .unwrap_or(false);
    let moved_from: Option<Option<String>> = if entity == Entity::Task && field == "topic_id" {
        Some(
            tx.query_row("SELECT topic_id FROM tasks WHERE id = ?1", [id], |r| {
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
    let part = match entity {
        Entity::CheckItem => Some("checklist"),
        Entity::TimeEntry => Some("time"),
        _ => None,
    };
    if let Some(part) = part.filter(|_| who == Writer::Client && field != "position") {
        let task: Option<String> = tx.query_row(
            &format!("SELECT task_id FROM {table} WHERE id = ?1"),
            [id],
            |r| r.get(0),
        )?;
        if let Some(task) = task {
            crate::activity::record_part(tx, &task, part, stamp, author)?;
        }
    }
    if matches!(entity, Entity::Task | Entity::Topic) && field == "status" {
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
        follow_topic(tx, id, from.as_deref(), stamp)?;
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

/// A task's labels with the one that's left in place of any that joined it
/// at the upgrade (`label_aliases`), or None when there's nothing to
/// change. A device can still name the old one, from before it.
fn merged_labels(tx: &Transaction<'_>, labels: &Value) -> rusqlite::Result<Option<Value>> {
    let Some(given) = labels.as_array().filter(|l| !l.is_empty()) else {
        return Ok(None);
    };
    let mut out: Vec<Value> = Vec::with_capacity(given.len());
    let mut joined = false;
    for l in given {
        let kept: Option<String> = match l.as_str() {
            Some(id) => tx
                .prepare_cached("SELECT label_id FROM label_aliases WHERE old_id = ?1")?
                .query_row([id], |r| r.get(0))
                .optional()?,
            None => None,
        };
        joined |= kept.is_some();
        let l = kept.map_or_else(|| l.clone(), Value::from);
        if !out.contains(&l) {
            out.push(l);
        }
    }
    Ok(joined.then_some(Value::Array(out)))
}

/// Whether a status value is an open one, for tasks and topics alike.
fn is_open(status: &Value) -> bool {
    status
        .as_str()
        .is_some_and(|s| s != "done" && s != "canceled")
}

/// After a task moves into a topic it drops its own space, since it
/// takes the topic's. After it leaves one it keeps the topic's main space
/// as its own, so it stays on that space's page. These are server
/// changes stamped at the move itself, so a later change to the task's
/// space, from the same push or the same write, still wins. The drop is
/// the exception when the space was set later than the move (on a device
/// that hadn't seen it yet): it's stamped just past that set, since a task
/// in a topic can't keep a space of its own, whatever came first.
fn follow_topic(
    tx: &Transaction<'_>,
    id: &str,
    from: Option<&str>,
    stamp: &Hlc,
) -> anyhow::Result<()> {
    let (topic, own): (Option<String>, Option<String>) = tx.query_row(
        "SELECT topic_id, space_id FROM tasks WHERE id = ?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let space = match (&topic, from) {
        (Some(_), _) if own.is_some() => Value::Null,
        (None, Some(from)) if own.is_none() => {
            let theirs: Option<String> = tx
                .query_row(
                    &format!(
                        "SELECT {} FROM topics p WHERE p.id = ?1 AND p.deleted = 0",
                        crate::space_items::topic_main("p")
                    ),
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
    if space.is_null() {
        let current: Option<Hlc> = tx
            .query_row(
                "SELECT hlc FROM changes
                 WHERE entity = 'task' AND entity_id = ?1 AND field = 'space_id'",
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
        "space_id",
        &space,
        &at,
        (Writer::Server, &Author::server()),
    )?;
    Ok(())
}

/// Checks that ids a field points at exist, then the entity's own rules
/// (src/rules). Deleted rows still count as existing, so a device that
/// hasn't seen a delete yet isn't turned away.
fn check_references(
    tx: &Transaction<'_>,
    entity: Entity,
    id: &str,
    field: &str,
    value: &Value,
) -> anyhow::Result<Result<(), Reject>> {
    if let Err(r) = crate::rules::id(entity, id, field, value) {
        return Ok(Err(r));
    }
    if let (Some(to), Some(ref_id)) = (model::reference(entity, field), value.as_str()) {
        if !crate::rules::exists(tx, to.table(), ref_id)? {
            return Ok(crate::rules::missing(to.as_str(), ref_id));
        }
    }
    crate::rules::check(tx, entity, id, field, value)
}

/// The id of a topic's or a space's canvas: `canvas_<its id>`.
pub fn canvas_id(home_id: &str) -> String {
    format!("canvas_{home_id}")
}

/// The id of a further space of the topic, task or note `item`, worked out
/// like a link's, so the same space added on two devices is one row.
pub fn space_item_id(item: &str, space: &str) -> String {
    stable_id("area", &format!("{item}|{space}"))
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
pub(crate) fn checkin_id_fits(id: &str, field: &str, value: &str) -> bool {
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
        for entity in ["task", "topic"] {
            let table = if entity == "task" { "tasks" } else { "topics" };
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
        for (entity, table, open) in [("task", "tasks", "todo"), ("topic", "topics", "active")] {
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
                change("space", "s1", "why", json!("Pay"), WALL, "mac"),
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
        assert_eq!(order, ["why", "name"]);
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
                change("task", "i1", "old_id", json!("PER-3"), WALL, "mac"),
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

    /// The tasks and topics as devices would see them, without the
    /// numbers the server hands out in arrival order.
    fn state(c: &Connection) -> Vec<String> {
        let mut stmt = c
            .prepare(
                "SELECT json_array(id, topic_id, parent_id, title, status, priority,
                        labels, space_id, completed_at, deleted)
                 FROM tasks ORDER BY id",
            )
            .unwrap();
        let mut out: Vec<String> = stmt
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let mut stmt = c
            .prepare("SELECT json_array(id, space_id, status) FROM topics ORDER BY id")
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
            change("space", "k", "name", json!("Kernels"), WALL, "mac"),
            change("space", "k2", "name", json!("RL"), WALL, "mac"),
            change("topic", "p1", "description", json!(""), WALL, "mac"),
            change("label", "l1", "name", json!("bug"), WALL, "mac"),
            change("task", "t1", "description", json!(""), WALL, "mac"),
            change("task", "t2", "description", json!(""), WALL, "mac"),
            change("task", "t3", "description", json!(""), WALL, "mac"),
        ];
        // Two devices' edits, some to the same fields, some that depend on
        // each other (a task moved into a topic while the other device
        // gives it a space of its own).
        let edits = [
            change("task", "t1", "topic_id", json!("p1"), WALL + 10, "mac"),
            change("task", "t1", "title", json!("A"), WALL + 11, "mac"),
            change("task", "t2", "parent_id", json!("t1"), WALL + 12, "mac"),
            change("task", "t1", "status", json!("done"), WALL + 13, "mac"),
            change("topic", "p1", "space_id", json!("k"), WALL + 14, "mac"),
            change("task", "t3", "status", json!(null), WALL + 15, "mac"),
            change("task", "t2", "labels", json!(["l1"]), WALL + 16, "mac"),
            change("task", "t1", "status", json!("todo"), WALL + 9, "phone"),
            change("task", "t1", "space_id", json!("k2"), WALL + 20, "phone"),
            change("task", "t1", "title", json!("B"), WALL + 21, "phone"),
            change("task", "t3", "space_id", json!("k"), WALL + 22, "phone"),
            change("task", "t2", "priority", json!(2), WALL + 23, "phone"),
            change("topic", "p1", "status", json!("active"), WALL + 24, "phone"),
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
            // Every order ends valid: a task in a topic has no space
            // of its own.
            let own: i64 = c
                .query_row(
                    "SELECT count(*) FROM tasks WHERE topic_id IS NOT NULL
                     AND space_id IS NOT NULL",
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
                change("task", "i1", "description", json!(""), WALL, "mac"),
                change("task", "i1", "description", json!(""), WALL + 1, "mac"),
                change("task", "i1", "topic_id", json!("p1"), WALL, "mac"),
                change("task", "i1", "labels", json!(["l1"]), WALL, "mac"),
                change("label", "l1", "name", json!("bug"), WALL, "mac"),
                change("task", "i1", "labels", json!(["l1"]), WALL + 1, "mac"),
                change("task", "i1", "topic_id", json!(null), WALL, "mac"),
            ],
        );
        assert_eq!(
            codes(out),
            [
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
    fn spaces_hold_topics_tasks_and_habits() {
        let mut c = conn();
        let out = push(
            &mut c,
            "mac",
            &[
                change("task", "t", "space_id", json!("rl"), WALL, "mac"),
                change("space", "rl", "name", json!("RL"), WALL, "mac"),
                change("space", "rl", "state", json!("active"), WALL, "mac"),
                change("topic", "p", "description", json!(""), WALL, "mac"),
                change("topic", "p", "space_id", json!("rl"), WALL, "mac"),
                change("habit", "h", "notes", json!(""), WALL, "mac"),
                change("habit", "h", "space_id", json!("rl"), WALL, "mac"),
                change("task", "t", "description", json!(""), WALL, "mac"),
                change("task", "t", "space_id", json!("rl"), WALL + 1, "mac"),
                change("task", "t", "space_id", json!(null), WALL + 2, "mac"),
            ],
        );
        assert_eq!(
            codes(out),
            [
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
            .query_row("SELECT state FROM spaces WHERE id = 'rl'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(state, "active");
        let linked: i64 = c
            .query_row(
                "SELECT (SELECT count(*) FROM topics WHERE space_id = 'rl')
                      + (SELECT count(*) FROM habits WHERE space_id = 'rl')
                      + (SELECT count(*) FROM tasks WHERE space_id = 'rl')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(linked, 2, "the task was unlinked again");
    }

    #[test]
    fn a_task_in_a_topic_takes_the_topics_space() {
        let mut c = conn();
        push(
            &mut c,
            "mac",
            &[
                change("space", "rl", "name", json!("RL"), WALL, "mac"),
                change("topic", "p", "name", json!("PPO"), WALL, "mac"),
                change("topic", "gone", "deleted", json!(true), WALL, "mac"),
                change("task", "t", "topic_id", json!("p"), WALL, "mac"),
                change("task", "u", "topic_id", json!("gone"), WALL, "mac"),
            ],
        );
        let out = push(
            &mut c,
            "mac",
            &[
                change("task", "t", "space_id", json!("rl"), WALL + 1, "mac"),
                change("task", "t", "space_id", json!(null), WALL + 2, "mac"),
                change("task", "u", "space_id", json!("rl"), WALL + 1, "mac"),
                change("task", "t", "topic_id", json!(null), WALL + 3, "mac"),
                change("task", "t", "space_id", json!("rl"), WALL + 4, "mac"),
            ],
        );
        assert_eq!(
            codes(out),
            ["space_follows_topic", "ok", "ok", "ok", "ok"],
            "a deleted topic holds nothing, and out of a topic it may have one"
        );
    }

    #[test]
    fn moving_a_task_into_or_out_of_a_topic_sets_its_space() {
        let mut c = conn();
        push(
            &mut c,
            "mac",
            &[
                change("space", "rl", "name", json!("RL"), WALL, "mac"),
                change("space", "k", "name", json!("Kernels"), WALL, "mac"),
                change("topic", "p", "space_id", json!("rl"), WALL, "mac"),
                change("topic", "bare", "name", json!("Bare"), WALL, "mac"),
                change("task", "t", "space_id", json!("k"), WALL, "mac"),
                change("task", "u", "title", json!("u"), WALL, "mac"),
            ],
        );
        let space = |c: &Connection, id: &str| -> Option<String> {
            c.query_row("SELECT space_id FROM tasks WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .unwrap()
        };
        // Into a topic: its own space goes.
        push(
            &mut c,
            "mac",
            &[change("task", "t", "topic_id", json!("p"), WALL + 1, "mac")],
        );
        assert_eq!(space(&c, "t"), None);
        // Out again: it keeps the topic's.
        push(
            &mut c,
            "mac",
            &[change(
                "task",
                "t",
                "topic_id",
                json!(null),
                WALL + 2,
                "mac",
            )],
        );
        assert_eq!(space(&c, "t").as_deref(), Some("rl"));
        // Out, then given another in the same push: that one wins.
        let out = push(
            &mut c,
            "phone",
            &[
                change("task", "u", "topic_id", json!("p"), WALL + 3, "phone"),
                change("task", "u", "topic_id", json!(null), WALL + 4, "phone"),
                change("task", "u", "space_id", json!("k"), WALL + 5, "phone"),
            ],
        );
        assert_eq!(codes(out), ["ok", "ok", "ok"]);
        assert_eq!(space(&c, "u").as_deref(), Some("k"));
        // A topic with no space leaves it with none.
        push(
            &mut c,
            "mac",
            &[change(
                "task",
                "t",
                "topic_id",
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
                "topic_id",
                json!(null),
                WALL + 7,
                "mac",
            )],
        );
        assert_eq!(space(&c, "t"), None);
        // Every device hears of it.
        let by_server: i64 = c
            .query_row(
                "SELECT count(*) FROM changes WHERE entity = 'task' AND entity_id = 't'
                 AND field = 'space_id' AND client_id = 'server'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(by_server, 1);
    }

    #[test]
    fn a_move_into_a_topic_drops_a_space_set_after_it() {
        let mut c = conn();
        push(
            &mut c,
            "mac",
            &[
                change("space", "k", "name", json!("Kernels"), WALL, "mac"),
                change("topic", "p", "name", json!("PPO"), WALL, "mac"),
                change("task", "t", "title", json!("t"), WALL, "mac"),
            ],
        );
        // The phone gives the task a space after the mac moved it into
        // a topic, but the phone's push lands first.
        let out = push(
            &mut c,
            "phone",
            &[change(
                "task",
                "t",
                "space_id",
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
                "topic_id",
                json!("p"),
                WALL + 10,
                "mac",
            )],
        );
        assert_eq!(codes(out), ["ok"]);
        let (topic, space): (Option<String>, Option<String>) = c
            .query_row(
                "SELECT topic_id, space_id FROM tasks WHERE id = 't'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(topic.as_deref(), Some("p"));
        assert_eq!(space, None, "a task in a topic keeps no space");
        // Devices learn the drop: it sorts after the phone's set.
        let hlc: String = c
            .query_row(
                "SELECT hlc FROM changes WHERE entity = 'task' AND entity_id = 't'
                 AND field = 'space_id'",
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
        let note = |id: &str| change("task", id, "status", json!(null), WALL + 1, "mac");
        let parent = |id: &str, p: &str| change("task", id, "parent_id", json!(p), WALL + 2, "mac");
        push(&mut c, "mac", &[t("n"), t("a"), t("b"), t("c")]);
        push(&mut c, "mac", &[note("n"), parent("b", "a")]);
        let out = push(
            &mut c,
            "mac",
            &[
                parent("n", "a"), // a note under a task
                parent("c", "n"), // a task under a note
                note("b"),        // a subtask becoming a note
                note("a"),        // a parent becoming a note
                note("c"),        // a plain task becoming a note: fine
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
    fn a_task_on_its_way_in_is_no_note_yet() {
        let mut c = conn();
        let set = |id: &str, f: &str, v: Value, ms| change("task", id, f, v, ms, "mac");
        let entry = change("timeentry", "e", "task_id", json!("b"), WALL, "mac");
        let out = push(
            &mut c,
            "mac",
            &[
                set("a", "title", json!("a"), WALL),
                // Its status comes last.
                set("b", "parent_id", json!("a"), WALL),
                set("b", "archived_at", json!(WALL as i64), WALL),
                entry,
                set("b", "status", json!("todo"), WALL),
                set("a", "status", json!("todo"), WALL),
            ],
        );
        assert!(out.iter().all(|o| *o == Outcome::Accepted), "{out:?}");
        let archived = |c: &Connection, id: &str| -> bool {
            let sql = "SELECT archived_at IS NOT NULL FROM tasks WHERE id = ?1";
            c.query_row(sql, [id], |r| r.get(0)).unwrap()
        };
        assert!(archived(&c, "b"), "it came archived");
        // An archived note that becomes a task comes back.
        let note = [
            set("n", "status", json!(null), WALL),
            set("n", "archived_at", json!(WALL as i64), WALL),
        ];
        push(&mut c, "mac", &note);
        assert!(archived(&c, "n"));
        push(
            &mut c,
            "mac",
            &[set("n", "status", json!("todo"), WALL + 1)],
        );
        assert!(!archived(&c, "n"));
    }

    #[test]
    fn notes_take_no_time() {
        let mut c = conn();
        let t = |id: &str| change("task", id, "title", json!(id), WALL, "mac");
        push(&mut c, "mac", &[t("n"), t("a")]);
        push(
            &mut c,
            "mac",
            &[change("task", "n", "status", json!(null), WALL, "mac")],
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
        assert_eq!(codes(out), ["note_time", "ok", "ok"]);
        let out = push(
            &mut c,
            "mac",
            &[change("task", "a", "status", json!(null), WALL + 1, "mac")],
        );
        assert_eq!(codes(out), ["ok"], "time it had stays");
    }

    fn short_ids(c: &Connection) -> Vec<(&'static str, Option<String>)> {
        c.prepare("SELECT id, short_id FROM tasks ORDER BY id")
            .unwrap()
            .query_map([], |r| {
                let id: String = r.get(0)?;
                Ok((&*id.leak(), r.get(1)?))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    /// A push as the engine runs one: a task without a short id gets one at
    /// the end.
    fn push_and_fill(c: &mut Connection, client: &str, changes: &[Change]) -> Vec<Outcome> {
        let out = push(c, client, changes);
        let tx = c.transaction().unwrap();
        crate::ids::fill_all(&tx, &mut Clock::new(SERVER_NODE), WALL).unwrap();
        tx.commit().unwrap();
        out
    }

    #[test]
    fn a_task_keeps_the_short_id_its_device_made() {
        let mut c = conn();
        let short = |id: &str, s: &str, ms| change("task", id, "short_id", json!(s), ms, "mac");
        let out = push_and_fill(
            &mut c,
            "mac",
            &[
                change("task", "a", "title", json!("a"), WALL, "mac"),
                short("a", "7k3m9x2q", WALL),
                change("task", "b", "title", json!("b"), WALL, "mac"),
            ],
        );
        assert_eq!(codes(out), ["ok", "ok", "ok"]);
        let made = short_ids(&c)[1].1.clone().unwrap();
        assert_eq!(short_ids(&c)[0], ("a", Some("7k3m9x2q".into())));
        let by: String = c
            .query_row(
                "SELECT client_id FROM changes WHERE entity_id = 'b' AND field = 'short_id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(by, SERVER_NODE, "devices learn the id through sync");

        // Once set it stays, whoever made it.
        let out = push_and_fill(
            &mut c,
            "mac",
            &[
                short("a", "aaaaaaaa", WALL + 1),
                short("b", "bbbbbbbb", WALL + 1),
                short("a", "7k3m9x2q", WALL + 2),
            ],
        );
        assert_eq!(codes(out), ["short_id_set", "short_id_set", "ok"]);
        assert_eq!(short_ids(&c)[1].1, Some(made));
    }

    #[test]
    fn a_label_that_joined_another_is_read_as_the_one_left() {
        let mut c = conn();
        c.execute_batch(
            "INSERT INTO labels (id, name, created_at, updated_at) VALUES ('bug', 'bug', 0, 0), ('own', 'own', 0, 0);
             INSERT INTO label_aliases (old_id, label_id) VALUES ('old', 'bug');",
        )
        .unwrap();
        let labels = |id: &str, l: Value| change("task", id, "labels", l, WALL, "mac");
        let out = push(
            &mut c,
            "mac",
            &[
                labels("a", json!(["old", "own", "bug"])),
                labels("b", json!(["own", "bug"])),
            ],
        );
        assert_eq!(codes(out), ["ok", "ok"]);
        let log: Vec<(String, String)> = c
            .prepare(
                "SELECT value, client_id FROM changes WHERE field = 'labels' ORDER BY entity_id",
            )
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let want = |v: &str, by: &str| (v.to_owned(), by.to_owned());
        assert_eq!(
            log,
            [
                want(r#"["bug","own"]"#, SERVER_NODE),
                want(r#"["own","bug"]"#, "mac")
            ],
            "the mac takes slate's back"
        );
    }

    #[test]
    fn two_devices_with_the_same_short_id_both_keep_their_task() {
        let mut c = conn();
        for (task, node) in [("a", "mac"), ("b", "phone")] {
            let out = push_and_fill(
                &mut c,
                node,
                &[
                    change("task", task, "short_id", json!("7k3m9x2q"), WALL, node),
                    change("task", task, "title", json!(task), WALL, node),
                ],
            );
            assert_eq!(codes(out), ["ok", "ok"], "{task}");
        }
        let ids = short_ids(&c);
        assert_eq!(ids[0].1.as_deref(), Some("7k3m9x2q"), "the first keeps it");
        assert!(ids[1].1.as_deref().is_some_and(|s| s != "7k3m9x2q"));
        let hlc: String = c
            .query_row(
                "SELECT hlc FROM changes WHERE entity_id = 'b' AND field = 'short_id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let theirs = Hlc {
            ms: WALL,
            counter: 0,
            node: "phone".into(),
        };
        assert!(hlc > theirs.to_string(), "newer, so the phone takes it");
        assert_eq!(title(&c, "b"), "b");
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
                change("habit", "h", "notes", json!(""), WALL, "mac"),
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
                change("task", "i", "description", json!(""), WALL, "mac"),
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
                change("task", "a", "description", json!(""), WALL, "mac"),
                change("task", "b", "description", json!(""), WALL, "mac"),
                change("task", "c", "description", json!(""), WALL, "mac"),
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
    fn a_space_holds_a_topic_or_a_task() {
        let mut c = conn();
        let (topic, task) = (space_item_id("t", "a"), space_item_id("i", "a"));
        assert!(topic.starts_with("area_") && topic.len() == 37, "{topic}");
        assert_ne!(topic, task);
        let ok = push(
            &mut c,
            "mac",
            &[
                change("space", "a", "name", json!("Home"), WALL, "mac"),
                change("space", "b", "name", json!("Garden"), WALL, "mac"),
                change("topic", "t", "description", json!(""), WALL, "mac"),
                change("task", "i", "description", json!(""), WALL, "mac"),
                change("spaceitem", &topic, "space_id", json!("a"), WALL, "mac"),
                change("spaceitem", &topic, "topic_id", json!("t"), WALL, "mac"),
                change("spaceitem", &task, "task_id", json!("i"), WALL, "mac"),
                change("spaceitem", &task, "space_id", json!("a"), WALL, "mac"),
            ],
        );
        assert!(ok.iter().all(|o| *o == Outcome::Accepted), "{ok:?}");
        let bad = push(
            &mut c,
            "phone",
            &[
                change(
                    "spaceitem",
                    &topic,
                    "space_id",
                    json!("b"),
                    WALL + 1,
                    "phone",
                ),
                change(
                    "spaceitem",
                    &topic,
                    "task_id",
                    json!("i"),
                    WALL + 1,
                    "phone",
                ),
                change(
                    "spaceitem",
                    &task,
                    "topic_id",
                    json!("t"),
                    WALL + 1,
                    "phone",
                ),
                change(
                    "spaceitem",
                    "x",
                    "space_id",
                    json!("nope"),
                    WALL + 1,
                    "phone",
                ),
                // The same space added on another device, then removed.
                change(
                    "spaceitem",
                    &topic,
                    "topic_id",
                    json!("t"),
                    WALL + 2,
                    "phone",
                ),
                change(
                    "spaceitem",
                    &topic,
                    "deleted",
                    json!(true),
                    WALL + 3,
                    "phone",
                ),
            ],
        );
        assert_eq!(
            codes(bad),
            [
                "space_item_ends",
                "space_item_ends",
                "space_item_ends",
                "missing_reference",
                "ok",
                "ok"
            ]
        );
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
                change("topic", "k", "description", json!(""), WALL, "mac"),
                change("task", "a", "description", json!(""), WALL, "mac"),
                change("canvas", "canvas_k", "topic_id", json!("k"), WALL, "mac"),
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
                change("canvas", "mine", "topic_id", json!("k"), WALL + 1, "mac"),
                change(
                    "canvas",
                    "canvas_rl",
                    "space_id",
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
                change("topic", "k", "description", json!(""), WALL, "mac"),
                change("canvas", "canvas_k", "topic_id", json!("k"), WALL, "mac"),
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
                change("note", "n", "text", json!("Donut tutorial"), WALL, "mac"),
                change("task", "i", "title", json!("Kept"), WALL, "mac"),
            ],
        );
        assert_eq!(codes(out), ["unknown_entity", "ok"]);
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
