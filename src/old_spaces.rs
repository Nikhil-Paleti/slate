//! Migration 43: the spaces that split everything in two are gone, and the
//! areas take over from them. It's written on the schema as it stood then,
//! with the names of that time, so an old database still upgrades the same
//! way: `interests` are what screens call spaces now, `projects` are topics.
//!
//! - With one old space, all it said about a task was "his". Only the topics
//!   that were in no area need a new home: an area with the space's name.
//! - With more, each becomes an area with its name, or joins the one that
//!   has it, and its topics, loose tasks, notes and habits are in it, beside
//!   the areas they were in.
//! - A deleted one becomes a deleted area with what it held, so
//!   `slate purge-space` can still take it away for good.
//! - Labels belong to everyone. Those with one name become one label.
//!
//! What it writes keeps the clock the field had, or gets the oldest there
//! is, so an edit made offline before the upgrade still wins.

use std::collections::HashMap;

use rusqlite::{OptionalExtension, Transaction, params};
use serde_json::{Value, json};

use crate::engine::{SERVER_NODE, space_item_id as area_item_id};
use crate::hlc;

const OLDEST: &str = "0000000000000000-00000-server";

/// The live areas of the topic or task in the row `t`, its own ones and
/// those an area item adds. `{end}` is the column that names the row there.
const LIVE_AREAS: &str = "SELECT a.id, a.state FROM interests a
    WHERE a.deleted = 0 AND (a.id = t.interest_id OR a.id IN (
        SELECT x.interest_id FROM areaitems x WHERE x.{end} = t.id AND x.deleted = 0))";

struct Space {
    id: String,
    key: String,
    name: String,
    deleted: bool,
}

/// Sets a field of a row that's there, and logs it so every device learns
/// it.
fn put(
    tx: &Transaction<'_>,
    (entity, table): (&str, &str),
    id: &str,
    field: &str,
    value: &Value,
) -> anyhow::Result<()> {
    let clock: Option<String> = tx
        .prepare_cached(
            "SELECT hlc FROM changes WHERE entity = ?1 AND entity_id = ?2 AND field = ?3",
        )?
        .query_row([entity, id, field], |r| r.get(0))
        .optional()?;
    // Taken out and put in again, so it gets a fresh seq.
    tx.prepare_cached("DELETE FROM changes WHERE entity = ?1 AND entity_id = ?2 AND field = ?3")?
        .execute([entity, id, field])?;
    tx.prepare_cached(
        "INSERT INTO changes (entity, entity_id, field, value, hlc, client_id, author)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
    )?
    .execute(params![
        entity,
        id,
        field,
        value.to_string(),
        clock.as_deref().unwrap_or(OLDEST),
        SERVER_NODE
    ])?;
    let sql: rusqlite::types::Value = match value {
        Value::Null => rusqlite::types::Value::Null,
        Value::Bool(b) => i64::from(*b).into(),
        Value::String(s) => s.clone().into(),
        other => other.to_string().into(),
    };
    tx.prepare_cached(&format!("UPDATE {table} SET {field} = ?1 WHERE id = ?2"))?
        .execute(params![sql, id])?;
    Ok(())
}

const AREA: (&str, &str) = ("interest", "interests");
const TOPIC: (&str, &str) = ("project", "projects");
const TASK: (&str, &str) = ("task", "tasks");
const HABIT: (&str, &str) = ("habit", "habits");
const LABEL: (&str, &str) = ("label", "labels");
const ITEM: (&str, &str) = ("areaitem", "areaitems");

fn ids(tx: &Transaction<'_>, sql: &str, args: &[&str]) -> rusqlite::Result<Vec<String>> {
    tx.prepare_cached(sql)?
        .query_map(rusqlite::params_from_iter(args), |r| r.get(0))?
        .collect()
}

/// A new area after the others.
fn new_area(tx: &Transaction<'_>, name: &str, deleted: bool) -> anyhow::Result<String> {
    let id = uuid::Uuid::now_v7().to_string();
    let last: String = tx.query_row(
        "SELECT coalesce(max(position), '') FROM interests WHERE deleted = 0",
        [],
        |r| r.get(0),
    )?;
    let place = crate::order::after(&last).unwrap_or_else(|| format!("{last}i"));
    let now = hlc::wall_ms() as i64;
    tx.execute(
        "INSERT INTO interests (id, created_at, updated_at) VALUES (?1, ?2, ?2)",
        params![id, now],
    )?;
    put(tx, AREA, &id, "name", &json!(name))?;
    put(tx, AREA, &id, "state", &json!("active"))?;
    put(tx, AREA, &id, "position", &json!(place))?;
    put(tx, AREA, &id, "deleted", &json!(deleted))?;
    // A new row, so no edit waits for it, and devices read when it was made
    // from its clock.
    tx.execute(
        "UPDATE changes SET hlc = ?1 WHERE entity = 'interest' AND entity_id = ?2",
        params![format!("{now:016}-00000-{SERVER_NODE}"), id],
    )?;
    Ok(id)
}

/// The live area with this name, or a new one. One that's closed doesn't
/// count: it would hide what goes in it.
fn area_named(tx: &Transaction<'_>, name: &str) -> anyhow::Result<String> {
    let there: Option<String> = tx
        .query_row(
            "SELECT id FROM interests
             WHERE deleted = 0 AND state <> 'archived' AND lower(trim(name)) = lower(trim(?1))
             ORDER BY position, id LIMIT 1",
            [name],
            |r| r.get(0),
        )
        .optional()?;
    match there {
        Some(id) => Ok(id),
        None => new_area(tx, name, false),
    }
}

/// Puts a topic or task in an area: as its main one if it has named none,
/// or as one more.
fn put_in(tx: &Transaction<'_>, kind: (&str, &str), id: &str, area: &str) -> anyhow::Result<()> {
    let own: Option<String> = tx.query_row(
        &format!("SELECT interest_id FROM {} WHERE id = ?1", kind.1),
        [id],
        |r| r.get(0),
    )?;
    match own {
        Some(own) if own == area => return Ok(()),
        Some(_) => {}
        None => return put(tx, kind, id, "interest_id", &json!(area)),
    }
    let item = area_item_id(id, area);
    let there: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM areaitems WHERE id = ?1 AND deleted = 0)",
        [&item],
        |r| r.get(0),
    )?;
    if there {
        return Ok(());
    }
    let now = hlc::wall_ms() as i64;
    tx.execute(
        "INSERT OR IGNORE INTO areaitems (id, created_at, updated_at) VALUES (?1, ?2, ?2)",
        params![item, now],
    )?;
    put(tx, ITEM, &item, "interest_id", &json!(area))?;
    put(tx, ITEM, &item, &format!("{}_id", kind.0), &json!(id))?;
    put(tx, ITEM, &item, "deleted", &json!(false))
}

/// "1 topic", "3 topics".
fn count(n: usize, one: &str) -> String {
    match n {
        1 => format!("1 {one}"),
        _ => format!("{n} {one}s"),
    }
}

/// Moves a live space's work into an area of its name.
fn move_live(tx: &Transaction<'_>, space: &Space, area: &str) -> anyhow::Result<String> {
    // Put in one more area, work that a closed one hides would be back in
    // every list, so it stays as it is.
    let shown = |end: &str| {
        let areas = LIVE_AREAS.replace("{end}", end);
        format!("(NOT EXISTS ({areas}) OR EXISTS ({areas} AND a.state <> 'archived'))")
    };
    let topics = ids(
        tx,
        &format!(
            "SELECT t.id FROM projects t WHERE t.space_id = ?1 AND {} ORDER BY t.rowid",
            shown("project_id")
        ),
        &[&space.id],
    )?;
    // Work in a topic is in the topic's areas.
    let tasks = ids(
        tx,
        &format!(
            "SELECT t.id FROM tasks t WHERE t.space_id = ?1
               AND NOT EXISTS (SELECT 1 FROM projects p WHERE p.id = t.project_id AND p.deleted = 0)
               AND {} ORDER BY t.rowid",
            shown("task_id")
        ),
        &[&space.id],
    )?;
    let habits = ids(
        tx,
        "SELECT h.id FROM habits h WHERE h.space_id = ?1 AND NOT EXISTS (
             SELECT 1 FROM interests a WHERE a.id = h.interest_id AND a.deleted = 0)
         ORDER BY h.rowid",
        &[&space.id],
    )?;
    for id in &topics {
        put_in(tx, TOPIC, id, area)?;
    }
    for id in &tasks {
        put_in(tx, TASK, id, area)?;
    }
    for id in &habits {
        put(tx, HABIT, id, "interest_id", &json!(area))?;
    }
    Ok(format!(
        "{:?} is one of your new spaces now, with {}, {} outside them and {}",
        space.name,
        count(topics.len(), "topic"),
        count(tasks.len(), "task or note").replace("task or notes", "tasks and notes"),
        count(habits.len(), "habit")
    ))
}

/// Keeps what a deleted space held together, in a deleted area.
fn move_deleted(tx: &Transaction<'_>, space: &Space, area: &str) -> anyhow::Result<()> {
    for kind in [TOPIC, TASK, HABIT, LABEL] {
        let left = ids(
            tx,
            &format!(
                "SELECT id FROM {} WHERE space_id = ?1 AND deleted = 0 ORDER BY rowid",
                kind.1
            ),
            &[&space.id],
        )?;
        for id in left {
            put(tx, kind, &id, "deleted", &json!(true))?;
        }
    }
    let topics = "SELECT id FROM projects WHERE space_id = ?1 ORDER BY rowid";
    for id in ids(tx, topics, &[&space.id])? {
        put_in(tx, TOPIC, &id, area)?;
    }
    let tasks = "SELECT t.id FROM tasks t WHERE t.space_id = ?1 AND NOT EXISTS (
                     SELECT 1 FROM projects p WHERE p.id = t.project_id AND p.space_id = ?1)
                 ORDER BY t.rowid";
    for id in ids(tx, tasks, &[&space.id])? {
        put_in(tx, TASK, &id, area)?;
    }
    let habits = "SELECT id FROM habits WHERE space_id = ?1 ORDER BY rowid";
    for id in ids(tx, habits, &[&space.id])? {
        put(tx, HABIT, &id, "interest_id", &json!(area))?;
    }
    Ok(())
}

/// Makes one label of those with one name, and puts it where the others
/// were. `label_aliases` keeps the ones that went, for a device that still
/// names one.
fn merge_labels(tx: &Transaction<'_>) -> anyhow::Result<usize> {
    let mut kept: HashMap<String, String> = HashMap::new();
    let mut gone: HashMap<String, String> = HashMap::new();
    // One that was everyone's first, then the one with the most on it.
    let all: Vec<(String, String)> = tx
        .prepare(
            "SELECT l.id, l.name FROM labels l WHERE l.deleted = 0 AND trim(l.name) <> ''
             ORDER BY l.space_id IS NOT NULL,
                      (SELECT count(*) FROM tasks t, json_each(t.labels) j
                       WHERE j.value = l.id AND t.deleted = 0) DESC,
                      l.created_at, l.id",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (id, name) in all {
        match kept.get(&name.trim().to_lowercase()) {
            None => {
                kept.insert(name.trim().to_lowercase(), id);
            }
            Some(one) => {
                gone.insert(id, one.clone());
            }
        }
    }
    if gone.is_empty() {
        return Ok(0);
    }
    let labeled: Vec<(String, String)> = tx
        .prepare("SELECT id, labels FROM tasks WHERE labels <> '[]' ORDER BY rowid")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (task, labels) in labeled {
        let had: Vec<String> = serde_json::from_str(&labels)?;
        let mut now: Vec<&String> = Vec::with_capacity(had.len());
        for l in &had {
            let l = gone.get(l).unwrap_or(l);
            if !now.contains(&l) {
                now.push(l);
            }
        }
        if now.len() != had.len() || now.iter().zip(&had).any(|(a, b)| *a != b) {
            put(tx, TASK, &task, "labels", &json!(now))?;
        }
    }
    let mut sorted: Vec<_> = gone.iter().collect();
    sorted.sort();
    for (id, one) in sorted {
        put(tx, LABEL, id, "deleted", &json!(true))?;
        tx.execute(
            "INSERT INTO label_aliases (old_id, label_id) VALUES (?1, ?2)",
            [id, one],
        )?;
    }
    Ok(gone.len())
}

/// Migration 43.
pub fn retire(tx: &Transaction<'_>) -> anyhow::Result<Vec<String>> {
    tx.execute_batch(include_str!("../migrations/043_old_spaces.sql"))?;
    let spaces: Vec<Space> = tx
        .prepare(
            "SELECT id, key, name, deleted FROM spaces ORDER BY deleted, position, created_at, id",
        )?
        .query_map([], |r| {
            let (key, name): (String, String) = (r.get(1)?, r.get(2)?);
            Ok(Space {
                id: r.get(0)?,
                name: match name.trim() {
                    "" => key.clone(),
                    n => n.to_owned(),
                },
                key,
                deleted: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    let mut said = Vec::new();
    let retire = |space: &Space, area: Option<&str>| {
        tx.execute(
            "INSERT INTO retired_spaces (id, key, name, space_id) VALUES (?1, ?2, ?3, ?4)",
            params![space.id, space.key.to_ascii_uppercase(), space.name, area],
        )
    };
    let (deleted, live): (Vec<&Space>, Vec<&Space>) = spaces.iter().partition(|s| s.deleted);
    match live.as_slice() {
        [] => {}
        [only] => {
            let homeless = ids(
                tx,
                &format!(
                    "SELECT t.id FROM projects t WHERE t.deleted = 0 AND t.space_id = ?1
                       AND NOT EXISTS ({}) ORDER BY t.rowid",
                    LIVE_AREAS.replace("{end}", "project_id")
                ),
                &[&only.id],
            )?;
            if !homeless.is_empty() {
                let area = area_named(tx, &only.name)?;
                for id in &homeless {
                    put_in(tx, TOPIC, id, &area)?;
                }
                said.push(format!(
                    "{} without a space went in {:?}",
                    count(homeless.len(), "topic"),
                    only.name
                ));
            }
            // An agent limited to the only space could see everything.
            retire(only, None)?;
        }
        several => {
            for space in several {
                let area = area_named(tx, &space.name)?;
                said.push(move_live(tx, space, &area)?);
                retire(space, Some(&area))?;
            }
        }
    }
    for space in deleted {
        let held: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM tasks WHERE space_id = ?1)
                 OR EXISTS (SELECT 1 FROM projects WHERE space_id = ?1)
                 OR EXISTS (SELECT 1 FROM habits WHERE space_id = ?1)
                 OR EXISTS (SELECT 1 FROM labels WHERE space_id = ?1)",
            [&space.id],
            |r| r.get(0),
        )?;
        if held {
            let area = new_area(tx, &space.name, true)?;
            move_deleted(tx, space, &area)?;
            retire(space, Some(&area))?;
        }
    }
    match merge_labels(tx)? {
        0 => {}
        n => said.push(format!(
            "{} had the name of another one, and joined it",
            count(n, "label")
        )),
    }
    Ok(said)
}

#[cfg(test)]
mod tests {
    use crate::db::migrate_to;
    use rusqlite::Connection;

    fn at_42(rows: &str) -> Connection {
        let mut c = Connection::open_in_memory().unwrap();
        migrate_to(&mut c, 42).unwrap();
        c.execute_batch(rows).unwrap();
        c
    }

    /// Every row of a query, each as its columns with a bar between.
    fn all(c: &Connection, sql: &str) -> Vec<String> {
        let mut s = c.prepare(sql).unwrap();
        let n = s.column_count();
        s.query_map([], |r| {
            let cell = |i| {
                Ok(match r.get::<_, rusqlite::types::Value>(i)? {
                    rusqlite::types::Value::Null => "-".into(),
                    rusqlite::types::Value::Integer(n) => n.to_string(),
                    rusqlite::types::Value::Text(t) => t,
                    other => format!("{other:?}"),
                })
            };
            Ok((0..n)
                .map(cell)
                .collect::<rusqlite::Result<Vec<_>>>()?
                .join("|"))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
    }

    /// Topics or tasks with the names of all their live areas, the main
    /// one first.
    fn homes(c: &Connection, table: &str, name: &str, end: &str) -> Vec<String> {
        all(
            c,
            &format!(
                "SELECT t.{name}, (SELECT group_concat(name, ', ') FROM (
                     SELECT a.name, a.id = t.interest_id AS main FROM interests a
                     WHERE a.deleted = 0 AND (a.id = t.interest_id OR a.id IN (
                         SELECT x.interest_id FROM areaitems x WHERE x.{end} = t.id AND x.deleted = 0))
                     ORDER BY main DESC, a.position))
                 FROM {table} t ORDER BY t.rowid"
            ),
        )
    }

    /// Every synced value this step wrote is in the log as it stands in its
    /// row, once, or a device would keep the old one.
    fn log_agrees(c: &Connection) {
        for (entity, table, field) in [
            ("interest", "interests", "name"),
            ("interest", "interests", "state"),
            ("interest", "interests", "deleted"),
            ("project", "projects", "interest_id"),
            ("project", "projects", "deleted"),
            ("task", "tasks", "interest_id"),
            ("task", "tasks", "labels"),
            ("task", "tasks", "deleted"),
            ("habit", "habits", "interest_id"),
            ("label", "labels", "deleted"),
            ("areaitem", "areaitems", "interest_id"),
        ] {
            let off = all(
                c,
                &format!(
                    "SELECT t.id, t.{field}, h.value FROM {table} t
                     JOIN changes h ON h.entity = '{entity}' AND h.entity_id = t.id AND h.field = '{field}'
                     WHERE t.{field} IS NOT (CASE json_type(h.value)
                         WHEN 'array' THEN h.value ELSE json_extract(h.value, '$') END)"
                ),
            );
            assert_eq!(off, [""; 0], "{entity}.{field}");
        }
    }

    /// His: one space, topics in areas and topics in none.
    #[test]
    fn one_space_gives_its_name_to_the_topics_without_an_area() {
        let mut c = at_42(
            "INSERT INTO spaces (id, name, key, created_at, updated_at) VALUES ('p', 'Personal', 'PER', 0, 0);
             INSERT INTO interests (id, name, state, position, deleted, created_at, updated_at) VALUES
                 ('k', 'Kernels', 'active', 'h', 0, 0, 0), ('x', 'Dropped', 'active', 'i', 1, 0, 0);
             INSERT INTO projects (id, name, space_id, interest_id, deleted, created_at, updated_at) VALUES
                 ('t1', 'CUDA', 'p', 'k', 0, 0, 0), ('t2', 'Taxes', 'p', NULL, 0, 0, 0),
                 ('t3', 'Lost its area', 'p', 'x', 0, 0, 0), ('t4', 'Deleted', 'p', NULL, 1, 0, 0);
             INSERT INTO tasks (id, title, space_id, project_id, interest_id, status, created_at, updated_at) VALUES
                 ('a', 'Tile it', 'p', 't1', NULL, 'todo', 0, 0), ('b', 'Loose', 'p', NULL, NULL, 'todo', 0, 0),
                 ('c', 'File it', 'p', 't2', NULL, 'backlog', 0, 0), ('d', 'Read', 'p', NULL, 'k', 'todo', 0, 0);
             INSERT INTO habits (id, name, space_id, created_at, updated_at) VALUES ('h', 'Run', 'p', 0, 0);",
        );
        let before = all(&c, "SELECT * FROM tasks");
        let said = migrate_to(&mut c, 43).unwrap();
        assert_eq!(said, ["2 topics without a space went in \"Personal\""]);
        assert_eq!(
            homes(&c, "projects", "name", "project_id"),
            [
                "CUDA|Kernels",
                "Taxes|Personal",
                "Lost its area|Personal",
                "Deleted|-"
            ]
        );
        assert_eq!(all(&c, "SELECT * FROM tasks"), before, "no task changed");
        assert_eq!(all(&c, "SELECT interest_id FROM habits"), ["-"]);
        assert_eq!(
            all(
                &c,
                "SELECT name, state, position > 'h' FROM interests WHERE deleted = 0"
            ),
            ["Kernels|active|0", "Personal|active|1"]
        );
        assert_eq!(
            all(&c, "SELECT key, name, space_id FROM retired_spaces"),
            ["PER|Personal|-"],
            "an agent limited to it still sees everything"
        );
        log_agrees(&c);
    }

    #[test]
    fn one_space_with_nothing_loose_changes_nothing() {
        let mut c = at_42(
            "INSERT INTO spaces (id, name, key, created_at, updated_at) VALUES ('p', 'Personal', 'PER', 0, 0);
             INSERT INTO tasks (id, title, space_id, created_at, updated_at) VALUES ('b', 'Loose', 'p', 0, 0);",
        );
        assert_eq!(migrate_to(&mut c, 43).unwrap(), [""; 0]);
        assert_eq!(all(&c, "SELECT * FROM interests"), [""; 0]);
        assert_eq!(all(&c, "SELECT * FROM changes"), [""; 0]);
        // A database with nothing in it, too.
        let mut c = at_42("");
        assert_eq!(migrate_to(&mut c, 43).unwrap(), [""; 0]);
    }

    #[test]
    fn several_spaces_become_areas_beside_the_ones_there_were() {
        let mut c = at_42(
            "INSERT INTO spaces (id, name, key, position, created_at, updated_at) VALUES
                 ('w', 'Work', 'WRK', 'a', 0, 0), ('g', 'garden ', 'GAR', 'b', 0, 0), ('e', '', 'EMP', 'c', 0, 0);
             INSERT INTO interests (id, name, state, position, created_at, updated_at) VALUES
                 ('k', 'Kernels', 'active', 'h', 0, 0), ('gg', 'Garden', 'someday', 'i', 0, 0),
                 ('z', 'Closed', 'archived', 'j', 0, 0);
             INSERT INTO projects (id, name, space_id, interest_id, created_at, updated_at) VALUES
                 ('t1', 'CUDA', 'w', 'k', 0, 0), ('t2', 'Launch', 'w', NULL, 0, 0),
                 ('t3', 'Beds', 'g', 'gg', 0, 0), ('t4', 'Put away', 'w', 'z', 0, 0);
             INSERT INTO tasks (id, title, space_id, project_id, interest_id, kind, created_at, updated_at) VALUES
                 ('a', 'In a topic', 'w', 't1', NULL, 'task', 0, 0), ('b', 'Loose', 'w', NULL, NULL, 'task', 0, 0),
                 ('c', 'In an area', 'w', NULL, 'k', 'note', 0, 0), ('d', 'Mulch', 'g', NULL, NULL, 'task', 0, 0),
                 ('n', 'No space yet', NULL, NULL, NULL, 'task', 0, 0);
             INSERT INTO habits (id, name, space_id, interest_id, created_at, updated_at) VALUES
                 ('h', 'Standup', 'w', NULL, 0, 0), ('i', 'Profile', 'w', 'k', 0, 0);
             INSERT INTO changes (entity, entity_id, field, value, hlc, client_id) VALUES
                 ('task', 'b', 'interest_id', 'null', '0000000000005000-00000-mac', 'mac');",
        );
        let said = migrate_to(&mut c, 43).unwrap();
        assert_eq!(
            said,
            [
                "\"Work\" is one of your new spaces now, with 2 topics, 2 tasks and notes outside them and 1 habit",
                "\"garden\" is one of your new spaces now, with 1 topic, 1 task or note outside them and 0 habits",
                "\"EMP\" is one of your new spaces now, with 0 topics, 0 tasks and notes outside them and 0 habits",
            ]
        );
        assert_eq!(
            homes(&c, "projects", "name", "project_id"),
            [
                "CUDA|Kernels, Work",
                "Launch|Work",
                "Beds|Garden",
                "Put away|Closed"
            ],
            "what a closed area hides stays hidden"
        );
        assert_eq!(
            homes(&c, "tasks", "title", "task_id"),
            [
                "In a topic|-",
                "Loose|Work",
                "In an area|Kernels, Work",
                "Mulch|Garden",
                "No space yet|-"
            ]
        );
        assert_eq!(
            all(
                &c,
                "SELECT h.name, a.name FROM habits h JOIN interests a ON a.id = h.interest_id"
            ),
            ["Standup|Work", "Profile|Kernels"]
        );
        assert_eq!(
            all(
                &c,
                "SELECT r.key, a.name FROM retired_spaces r JOIN interests a ON a.id = r.space_id ORDER BY r.key"
            ),
            ["EMP|EMP", "GAR|Garden", "WRK|Work"]
        );
        // An edit made offline before the upgrade is newer than the move,
        // whose clock is the one the field had, or the oldest. Only a new
        // area, which no edit can be waiting for, says when it was made.
        assert_eq!(
            all(
                &c,
                "SELECT DISTINCT hlc FROM changes c WHERE client_id = 'server' AND NOT EXISTS (
                     SELECT 1 FROM interests a WHERE a.id = c.entity_id AND a.name IN ('EMP', 'Work'))
                 ORDER BY hlc"
            ),
            [super::OLDEST, "0000000000005000-00000-mac"]
        );
        log_agrees(&c);
    }

    #[test]
    fn a_deleted_space_stays_deleted_with_what_it_held() {
        let mut c = at_42(
            "INSERT INTO spaces (id, name, key, deleted, created_at, updated_at) VALUES
                 ('p', 'Personal', 'PER', 0, 0, 0), ('w', 'Work', 'WRK', 1, 0, 0), ('v', 'Void', 'VOI', 1, 0, 0);
             INSERT INTO interests (id, name, state, created_at, updated_at) VALUES ('k', 'Work', 'active', 0, 0);
             INSERT INTO labels (id, space_id, name, created_at, updated_at) VALUES ('l', 'w', 'secret', 0, 0);
             INSERT INTO projects (id, name, space_id, interest_id, deleted, created_at, updated_at) VALUES
                 ('t1', 'Launch', 'w', 'k', 1, 0, 0);
             INSERT INTO tasks (id, title, space_id, project_id, deleted, created_at, updated_at) VALUES
                 ('a', 'In it', 'w', 't1', 1, 0, 0), ('b', 'Loose', 'w', NULL, 1, 0, 0),
                 ('left', 'A device sent it late', 'w', NULL, 0, 0, 0), ('mine', 'Mine', 'p', NULL, 0, 0, 0);",
        );
        assert_eq!(migrate_to(&mut c, 43).unwrap(), [""; 0]);
        assert_eq!(
            all(&c, "SELECT id FROM tasks WHERE deleted = 0"),
            ["mine"],
            "nothing of it comes back"
        );
        assert_eq!(all(&c, "SELECT deleted FROM labels"), ["1"]);
        let area = all(&c, "SELECT space_id FROM retired_spaces WHERE key = 'WRK'").remove(0);
        assert_eq!(
            all(
                &c,
                &format!("SELECT name, deleted FROM interests WHERE id = '{area}'")
            ),
            ["Work|1"],
            "not the live area with its name"
        );
        assert_eq!(
            all(
                &c,
                &format!("SELECT project_id FROM areaitems WHERE interest_id = '{area}'")
            ),
            ["t1"]
        );
        assert_eq!(
            all(
                &c,
                &format!("SELECT id FROM tasks WHERE interest_id = '{area}' ORDER BY id")
            ),
            ["b", "left"]
        );
        assert_eq!(
            all(&c, "SELECT key FROM retired_spaces ORDER BY key"),
            ["PER", "WRK"],
            "an empty one leaves nothing"
        );
        log_agrees(&c);
    }

    #[test]
    fn labels_with_one_name_become_one() {
        let mut c = at_42(
            r#"INSERT INTO spaces (id, name, key, position, created_at, updated_at) VALUES
                 ('w', 'Work', 'WRK', 'a', 0, 0), ('p', 'Personal', 'PER', 'b', 0, 0);
             INSERT INTO labels (id, space_id, name, created_at, updated_at) VALUES
                 ('bug-w', 'w', 'Bug', 0, 0), ('bug-p', 'p', 'bug', 0, 0), ('all', NULL, 'errand', 9, 0),
                 ('err-p', 'p', 'Errand ', 0, 0), ('own', 'p', 'gym', 0, 0);
             INSERT INTO tasks (id, title, space_id, labels, created_at, updated_at) VALUES
                 ('a', 'A', 'w', '["bug-w"]', 0, 0), ('b', 'B', 'p', '["bug-p","own"]', 0, 0),
                 ('c', 'C', 'p', '["err-p","bug-p","all"]', 0, 0);
             INSERT INTO changes (entity, entity_id, field, value, hlc, client_id) VALUES
                 ('task', 'c', 'labels', '["err-p","bug-p","all"]', '0000000000005000-00000-mac', 'mac');"#,
        );
        let said = migrate_to(&mut c, 43).unwrap();
        assert_eq!(
            said.last().unwrap(),
            "2 labels had the name of another one, and joined it"
        );
        assert_eq!(
            all(&c, "SELECT id FROM labels WHERE deleted = 0 ORDER BY id"),
            ["all", "bug-p", "own"],
            "the shared one, else the one on most tasks"
        );
        assert_eq!(
            all(&c, "SELECT id, labels FROM tasks ORDER BY id"),
            [
                r#"a|["bug-p"]"#,
                r#"b|["bug-p","own"]"#,
                r#"c|["all","bug-p"]"#
            ]
        );
        assert_eq!(
            all(
                &c,
                "SELECT old_id, label_id FROM label_aliases ORDER BY old_id"
            ),
            ["bug-w|bug-p", "err-p|all"]
        );
        assert_eq!(
            all(
                &c,
                "SELECT hlc FROM changes WHERE entity_id = 'c' AND field = 'labels'"
            ),
            ["0000000000005000-00000-mac"]
        );
        log_agrees(&c);
    }
}
