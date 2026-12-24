//! The tasks a review reads, and small helpers for its days.

use std::collections::HashMap;

use jiff::civil::Date;
use rusqlite::Connection;
use serde_json::{Value, json};

use crate::habits::{habit_day, server_zone};
use crate::timer::LIVE;

/// A task or note, with who made it and who closed it.
#[derive(Debug, Clone, Default)]
pub struct Work {
    pub id: String,
    pub short_id: Option<String>,
    pub old_id: Option<String>,
    pub title: String,
    pub note: bool,
    pub status: Option<String>,
    pub created_at: i64,
    pub closed_at: Option<i64>,
    /// The day it's planned for now, YYYY-MM-DD.
    pub do_on: Option<Date>,
    /// The last day, for one that takes several, as it's kept: it means
    /// nothing unless it's after `do_on`.
    pub do_until: Option<Date>,
    /// Minutes.
    pub estimate: Option<i64>,
    pub parent: Option<String>,
    /// The agent that made it, or None for the owner.
    pub made_by: Option<String>,
    /// The agent that gave it the status it has.
    pub set_by: Option<String>,
    /// All the time on it, ever.
    pub time_ms: i64,
}

impl Work {
    /// When it was done, if it is.
    pub fn done_at(&self) -> Option<i64> {
        self.closed_at
            .filter(|_| !self.note && self.status.as_deref() == Some("done"))
    }

    pub fn canceled(&self) -> bool {
        self.status.as_deref() == Some("canceled")
    }

    /// How a review names it.
    pub fn named(&self) -> Value {
        json!({
            "id": self.id,
            "short_id": self.short_id,
            "old_id": self.old_id,
            "title": self.title,
            "closed_at": self.closed_at,
        })
    }
}

/// Every task and note that isn't deleted, by id.
pub fn load(c: &Connection) -> rusqlite::Result<HashMap<String, Work>> {
    let mut stmt = c.prepare(&format!(
        "WITH spent AS (
             SELECT e.task_id AS id, sum(max(0, e.ended_at - e.started_at)) AS ms
             FROM timeentries e WHERE {LIVE} GROUP BY 1),
         made AS (
             SELECT task_id AS id, max(agent) AS agent FROM agent_changes
             WHERE field = 'made' GROUP BY 1)
         SELECT t.id, t.short_id, t.old_id, t.title, t.status IS NULL, t.status, t.created_at,
                t.closed_at, t.do_on, t.estimate, t.parent_id, made.agent, ch.agent,
                coalesce(spent.ms, 0), t.do_until
         FROM tasks t
         LEFT JOIN spent ON spent.id = t.id
         LEFT JOIN made ON made.id = t.id
         LEFT JOIN changes ch ON ch.entity = 'task' AND ch.entity_id = t.id AND ch.field = 'status'
         WHERE t.deleted = 0"
    ))?;
    stmt.query_map([], |r| {
        let work = Work {
            id: r.get(0)?,
            short_id: r.get(1)?,
            old_id: r.get(2)?,
            title: r.get(3)?,
            note: r.get(4)?,
            status: r.get(5)?,
            created_at: r.get(6)?,
            closed_at: r.get(7)?,
            do_on: r
                .get::<_, Option<String>>(8)?
                .and_then(|d| crate::habits::parse_date(&d)),
            estimate: r.get(9)?,
            parent: r.get(10)?,
            made_by: r.get(11)?,
            set_by: r.get(12)?,
            time_ms: r.get(13)?,
            do_until: r
                .get::<_, Option<String>>(14)?
                .and_then(|d| crate::habits::parse_date(&d)),
        };
        Ok((work.id.clone(), work))
    })?
    .collect()
}

/// The slate day (4 AM to 4 AM) a moment falls on.
pub fn day_of(ms: i64) -> Date {
    let at = jiff::Timestamp::from_millisecond(ms).unwrap_or_default();
    habit_day(at, server_zone())
}
