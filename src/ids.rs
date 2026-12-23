//! A task's ids besides its row's own: `short_id`, 8 random characters for
//! people and agents (`slate_core::short_id`), and for a task from before
//! those, `old_id` (PER-12). Every PER-12 a task ever had is in `old_ids`
//! and still finds it.
//!
//! The device that makes a task makes its short id. The server makes one
//! for a task without, and a new one for the later of two tasks that came
//! with the same.

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde_json::Value;

use crate::engine::{self, Author};
use crate::hlc::Clock;
use crate::model::{Entity, Writer};

/// The id of the live or deleted task `given` names: by its short id, by an
/// old one, or by the row's own id.
pub fn find(c: &Connection, given: &str) -> rusqlite::Result<Option<String>> {
    let given = given.trim();
    if let Some(short) = slate_core::short_id::read(given) {
        let found = c
            .prepare_cached("SELECT id FROM tasks WHERE short_id = ?1")?
            .query_row([short], |r| r.get(0))
            .optional()?;
        if found.is_some() {
            return Ok(found);
        }
    }
    c.prepare_cached(
        "SELECT task_id FROM old_ids WHERE old_id = ?1
         UNION ALL SELECT id FROM tasks WHERE id = ?2
         LIMIT 1",
    )?
    .query_row([given.to_ascii_uppercase().as_str(), given], |r| r.get(0))
    .optional()
}

/// A task's short id, if it has one yet.
pub fn of(c: &Connection, task: &str) -> rusqlite::Result<Option<String>> {
    Ok(
        c.prepare_cached("SELECT short_id FROM tasks WHERE id = ?1")?
            .query_row([task], |r| r.get(0))
            .optional()?
            .flatten(),
    )
}

/// Whether another task than `task` has this short id.
pub fn taken(c: &Connection, short: &str, task: &str) -> rusqlite::Result<bool> {
    c.prepare_cached("SELECT EXISTS (SELECT 1 FROM tasks WHERE short_id = ?1 AND id <> ?2)")?
        .query_row([short, task], |r| r.get(0))
}

/// A short id no task has.
pub fn make(c: &Connection) -> rusqlite::Result<String> {
    for n in 0.. {
        let short = candidate(c, n)?;
        if !taken(c, &short, "")? {
            return Ok(short);
        }
    }
    unreachable!("the loop ends when an id is free")
}

/// SQLite's own random bytes, which it seeds from the system's.
#[cfg(not(test))]
fn candidate(c: &Connection, _try: i64) -> rusqlite::Result<String> {
    let bytes: [u8; 5] = c.query_row("SELECT randomblob(5)", [], |r| r.get(0))?;
    Ok(slate_core::short_id::encode(bytes))
}

/// In tests a task's short id counts up (00000001 is the first task's), so
/// they can name one.
#[cfg(test)]
fn candidate(c: &Connection, again: i64) -> rusqlite::Result<String> {
    let made: i64 = c.query_row(
        "SELECT count(*) FROM tasks WHERE short_id IS NOT NULL",
        [],
        |r| r.get(0),
    )?;
    Ok(format!("{:08}", made + 1 + again))
}

/// Gives `task` a short id if it has none, as a server change so every
/// device learns it.
pub fn fill(tx: &Transaction<'_>, clock: &mut Clock, task: &str, wall: u64) -> anyhow::Result<()> {
    let missing: bool = tx
        .prepare_cached("SELECT short_id IS NULL FROM tasks WHERE id = ?1")?
        .query_row([task], |r| r.get(0))?;
    if !missing {
        return Ok(());
    }
    let short = make(tx)?;
    let stamp = clock.tick(wall);
    engine::apply(
        tx,
        Entity::Task,
        task,
        "short_id",
        &Value::from(short),
        &stamp,
        (Writer::Server, &Author::server()),
    )?;
    Ok(())
}

/// [`fill`] for every task without one, at the end of a push: a device
/// sends a task a field at a time, and its short id may not come first.
pub fn fill_all(tx: &Transaction<'_>, clock: &mut Clock, wall: u64) -> anyhow::Result<()> {
    let without: Vec<String> = tx
        .prepare_cached("SELECT id FROM tasks WHERE short_id IS NULL ORDER BY rowid")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    for id in without {
        fill(tx, clock, &id, wall)?;
    }
    Ok(())
}

/// Migration 42's work in Rust: a random short id for every task, with the
/// oldest clock, as nothing else has written one.
pub fn give_all(tx: &Transaction<'_>) -> rusqlite::Result<usize> {
    let ids: Vec<String> = tx
        .prepare("SELECT id FROM tasks WHERE short_id IS NULL ORDER BY rowid")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    for id in &ids {
        let short = make(tx)?;
        tx.prepare_cached("UPDATE tasks SET short_id = ?1 WHERE id = ?2")?
            .execute(params![short, id])?;
    }
    Ok(ids.len())
}
