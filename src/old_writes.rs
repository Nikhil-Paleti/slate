//! How migrations 19 and 20 write tasks: each field a change of slate's
//! own, on the schema as it stood when they shipped. It's kept apart from
//! today's engine, whose names and rules have moved on, so an old database
//! still upgrades the same way.

use anyhow::Context;
use rusqlite::{Transaction, params};
use serde_json::Value;

use crate::engine::SERVER_NODE;
use crate::hlc::{self, Clock, Hlc};

pub struct Writer<'a> {
    tx: &'a Transaction<'a>,
    clock: Clock,
}

impl<'a> Writer<'a> {
    /// Its clock starts past every stored change.
    pub fn new(tx: &'a Transaction<'a>) -> anyhow::Result<Self> {
        let max: Option<String> = tx.query_row("SELECT max(hlc) FROM changes", [], |r| r.get(0))?;
        let mut clock = Clock::new(SERVER_NODE);
        if let Some(max) = max {
            let seen: Hlc = max.parse().context("corrupt hlc in change log")?;
            clock.observe(&seen, hlc::wall_ms());
        }
        Ok(Self { tx, clock })
    }

    /// Sets one field of a task, making the task if it's new.
    pub fn set(&mut self, id: &str, field: &str, value: &Value) -> anyhow::Result<()> {
        let stamp = self.clock.tick(hlc::wall_ms());
        let ms = stamp.ms as i64;
        self.tx.execute(
            "DELETE FROM changes WHERE entity = 'task' AND entity_id = ?1 AND field = ?2",
            [id, field],
        )?;
        self.tx.execute(
            "INSERT INTO changes (entity, entity_id, field, value, hlc, client_id, author)
             VALUES ('task', ?1, ?2, ?3, ?4, ?5, ?5)",
            params![id, field, value.to_string(), stamp.to_string(), SERVER_NODE],
        )?;
        self.tx.execute(
            "INSERT INTO tasks (id, created_at, updated_at) VALUES (?1, ?2, ?2)
             ON CONFLICT (id) DO UPDATE SET updated_at = max(updated_at, excluded.updated_at)",
            params![id, ms],
        )?;
        let sql = match value {
            Value::Null => rusqlite::types::Value::Null,
            Value::Bool(b) => i64::from(*b).into(),
            Value::Number(n) => n.as_i64().context("a whole number")?.into(),
            Value::String(s) => s.clone().into(),
            other => other.to_string().into(),
        };
        self.tx.execute(
            &format!("UPDATE tasks SET {field} = ?1 WHERE id = ?2"),
            params![sql, id],
        )?;
        if field == "status" {
            self.tx.execute(
                "UPDATE tasks SET completed_at = CASE WHEN status = 'done' THEN ?1 END
                 WHERE id = ?2",
                params![ms, id],
            )?;
        }
        Ok(())
    }

    /// Gives a task the next number in its space, as slate did then.
    pub fn number(&mut self, id: &str) -> anyhow::Result<()> {
        let next: i64 = self.tx.query_row(
            "INSERT INTO task_counters (space_id, last)
             SELECT space_id, 1 FROM tasks WHERE id = ?1
             ON CONFLICT (space_id) DO UPDATE SET last = last + 1
             RETURNING last",
            [id],
            |r| r.get(0),
        )?;
        self.set(id, "number", &next.into())
    }
}
