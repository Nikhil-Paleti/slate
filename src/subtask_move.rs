//! Migration 50: subtasks become tasks of their own, each related to the
//! task it was under. Nothing is deleted. It's written on the schema as it
//! stood then.
//!
//! - The two get a link that says they're related, unless a link joins them
//!   already. Its id comes from the two tasks, as any link's does.
//! - One in no topic and no space was listed where its parent is, so it
//!   goes there: in the parent's topic, or its spaces.
//! - One that only its parent kept out of the lists, by being archived or in
//!   a closed topic or space, is archived itself, or it would come back.
//!
//! Each change is logged with the clock that comes right after the one it
//! replaces, so devices take it, and an edit made offline after that still
//! wins.

use rusqlite::{OptionalExtension, Transaction, params};
use serde_json::{Value, json};

use crate::engine::{SERVER_NODE, space_item_id};
use crate::hlc::Hlc;
use crate::links::link_id;

/// A task under another, with what's needed of both.
struct Subtask {
    id: String,
    deleted: bool,
    parent: String,
    created_at: i64,
    /// In a topic or a space of its own.
    placed: bool,
    /// Where it can go: a deleted topic is only for a deleted task, which
    /// `slate purge-space` finds by it.
    parent_topic: Option<String>,
    parent_space: Option<String>,
    /// When its parent, or its parent's topic, was archived.
    parent_archived: Option<i64>,
    /// Out of the lists before the move.
    hidden: bool,
}

/// The clock with this time, made by the server.
fn at(ms: i64) -> Hlc {
    Hlc {
        ms: ms.max(0) as u64,
        counter: 0,
        node: SERVER_NODE.into(),
    }
}

/// Sets a field of a row that's there and logs it: right after the clock
/// it had, or at `first` when it was never set.
fn put(
    tx: &Transaction<'_>,
    (entity, table): (&str, &str),
    id: &str,
    field: &str,
    value: &Value,
    first: Hlc,
) -> anyhow::Result<()> {
    let had: Option<String> = tx
        .prepare_cached(
            "SELECT hlc FROM changes WHERE entity = ?1 AND entity_id = ?2 AND field = ?3",
        )?
        .query_row([entity, id, field], |r| r.get(0))
        .optional()?;
    let stamp = match had.and_then(|h| h.parse::<Hlc>().ok()) {
        Some(h) => h.just_after(SERVER_NODE),
        None => first,
    };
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
        stamp.to_string(),
        SERVER_NODE
    ])?;
    let sql: rusqlite::types::Value = match value {
        Value::Null => rusqlite::types::Value::Null,
        Value::Bool(b) => i64::from(*b).into(),
        Value::Number(n) => n.as_i64().into(),
        Value::String(s) => s.clone().into(),
        other => other.to_string().into(),
    };
    tx.prepare_cached(&format!("UPDATE {table} SET {field} = ?1 WHERE id = ?2"))?
        .execute(params![sql, id])?;
    Ok(())
}

/// SQL for whether the task `t` is out of the lists: it's archived, or its
/// topic is closed, or every space it's in is.
fn away(t: &str) -> String {
    let spaces = format!(
        "SELECT 1 FROM spaces s LEFT JOIN topics st ON st.id = {t}.topic_id
         WHERE s.deleted = 0 AND (s.id = {t}.space_id OR s.id = st.space_id OR s.id IN (
             SELECT x.space_id FROM spaceitems x
             WHERE x.deleted = 0 AND (x.task_id = {t}.id OR x.topic_id = {t}.topic_id)))"
    );
    format!(
        "({t}.archived_at IS NOT NULL
          OR EXISTS (SELECT 1 FROM topics a WHERE a.id = {t}.topic_id AND a.archived_at IS NOT NULL)
          OR (EXISTS ({spaces}) AND NOT EXISTS ({spaces} AND s.state <> 'archived')))"
    )
}

const TASK: (&str, &str) = ("task", "tasks");
const LINK: (&str, &str) = ("link", "links");
const ITEM: (&str, &str) = ("spaceitem", "spaceitems");

fn subtasks(tx: &Transaction<'_>) -> rusqlite::Result<Vec<Subtask>> {
    tx.prepare(&format!(
        "SELECT t.id, t.deleted, p.id, t.created_at,
                t.topic_id IS NOT NULL OR t.space_id IS NOT NULL OR EXISTS (
                    SELECT 1 FROM spaceitems x WHERE x.task_id = t.id AND x.deleted = 0),
                CASE WHEN pt.deleted = 0 OR t.deleted = 1 THEN pt.id END, p.space_id,
                coalesce(p.archived_at, pt.archived_at), {} OR {}
         FROM tasks t JOIN tasks p ON p.id = t.parent_id
         LEFT JOIN topics pt ON pt.id = p.topic_id
         WHERE p.id <> t.id
         ORDER BY t.created_at, t.position, t.id",
        away("t"),
        away("p")
    ))?
    .query_map([], |r| {
        Ok(Subtask {
            id: r.get(0)?,
            deleted: r.get(1)?,
            parent: r.get(2)?,
            created_at: r.get(3)?,
            placed: r.get(4)?,
            parent_topic: r.get(5)?,
            parent_space: r.get(6)?,
            parent_archived: r.get(7)?,
            hidden: r.get(8)?,
        })
    })?
    .collect()
}

/// Relates a subtask to its parent. Whether it had to: a link between the
/// two that's there already stays as it is.
fn relate(tx: &Transaction<'_>, t: &Subtask) -> anyhow::Result<bool> {
    if crate::links::connected(tx, &t.id, &t.parent)? {
        return Ok(false);
    }
    let id = link_id(&t.id, &t.parent, "relates");
    // As old as the subtask, so links list in the order the tasks were made.
    let first = at(t.created_at);
    let made: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM links WHERE id = ?1 AND from_id IS NOT NULL
                          AND to_id IS NOT NULL)",
        [&id],
        |r| r.get(0),
    )?;
    if !made {
        tx.execute(
            "INSERT OR IGNORE INTO links (id, created_at, updated_at) VALUES (?1, ?2, ?2)",
            params![id, t.created_at],
        )?;
        let (from, to) = match t.id < t.parent {
            true => (&t.id, &t.parent),
            false => (&t.parent, &t.id),
        };
        put(tx, LINK, &id, "from_id", &json!(from), first.clone())?;
        put(tx, LINK, &id, "to_id", &json!(to), first.clone())?;
        put(tx, LINK, &id, "kind", &json!("relates"), first.clone())?;
    }
    put(tx, LINK, &id, "deleted", &json!(false), first)?;
    Ok(true)
}

/// Puts a subtask that's in no topic and no space where its parent is.
/// Whether there was somewhere to go.
fn go_home(tx: &Transaction<'_>, t: &Subtask) -> anyhow::Result<bool> {
    if t.placed {
        return Ok(false);
    }
    if let Some(topic) = &t.parent_topic {
        put(tx, TASK, &t.id, "topic_id", &json!(topic), at(0))?;
        return Ok(true);
    }
    if let Some(space) = &t.parent_space {
        put(tx, TASK, &t.id, "space_id", &json!(space), at(0))?;
    }
    let more: Vec<String> = tx
        .prepare_cached(
            "SELECT space_id FROM spaceitems
             WHERE task_id = ?1 AND deleted = 0 AND space_id IS NOT NULL ORDER BY created_at, id",
        )?
        .query_map([&t.parent], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    for space in &more {
        let item = space_item_id(&t.id, space);
        tx.execute(
            "INSERT OR IGNORE INTO spaceitems (id, created_at, updated_at) VALUES (?1, ?2, ?2)",
            params![item, t.created_at],
        )?;
        put(tx, ITEM, &item, "space_id", &json!(space), at(0))?;
        put(tx, ITEM, &item, "task_id", &json!(t.id), at(0))?;
        put(tx, ITEM, &item, "deleted", &json!(false), at(0))?;
    }
    Ok(t.parent_space.is_some() || !more.is_empty())
}

/// Archives a subtask that only its parent kept out of the lists. Whether it
/// had to.
fn stay_hidden(tx: &Transaction<'_>, t: &Subtask) -> anyhow::Result<bool> {
    let away: bool = tx.query_row(
        &format!("SELECT {} FROM tasks t WHERE t.id = ?1", away("t")),
        [&t.id],
        |r| r.get(0),
    )?;
    if away || !t.hidden {
        return Ok(false);
    }
    let when = t.parent_archived.unwrap_or(crate::hlc::wall_ms() as i64);
    put(tx, TASK, &t.id, "archived_at", &json!(when), at(0))?;
    Ok(true)
}

/// The move, and what it did, for `slate migrate` to say.
pub fn relate_subtasks(tx: &Transaction<'_>) -> anyhow::Result<Vec<String>> {
    let (mut moved, mut linked, mut homes, mut archived) = (0, 0, 0, 0);
    for t in subtasks(tx)? {
        let new_link = relate(tx, &t)?;
        let new_home = go_home(tx, &t)?;
        let hid = stay_hidden(tx, &t)?;
        if !t.deleted {
            moved += 1;
            linked += usize::from(!new_link);
            homes += usize::from(new_home);
            archived += usize::from(hid);
        }
    }
    let under: Vec<String> = tx
        .prepare("SELECT id FROM tasks WHERE parent_id IS NOT NULL ORDER BY rowid")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    for id in &under {
        put(tx, TASK, id, "parent_id", &Value::Null, at(0))?;
    }
    let led: usize = tx.query_row(
        "SELECT count(*) FROM links l JOIN tasks a ON a.id = l.from_id JOIN tasks b ON b.id = l.to_id
         WHERE l.deleted = 0 AND l.kind = 'source' AND a.deleted = 0 AND b.deleted = 0",
        [],
        |r| r.get(0),
    )?;
    let say = |n: usize, one: &str, many: &str| match n {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{n} {many}")),
    };
    Ok([
        say(
            moved,
            "subtask is a task of its own now, related to the task it was under",
            "subtasks are tasks of their own now, each related to the task it was under",
        ),
        say(
            linked,
            "of them was linked to it already, and that link stays as it was",
            "of them were linked to it already, and those links stay as they were",
        ),
        say(
            homes,
            "of them was in no topic or space, and went where that task is",
            "of them were in no topic or space, and went where that task is",
        ),
        say(
            archived,
            "of them is archived now, as that task is",
            "of them are archived now, as that task is",
        ),
        say(
            led,
            "link that said one task led to another reads as related now",
            "links that said one task led to another read as related now",
        ),
    ]
    .into_iter()
    .flatten()
    .collect())
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;
    use serde_json::{Value, json};

    use super::*;
    use crate::db::migrate_to;
    use crate::engine::{Author, Change, Outcome, apply_remote};
    use crate::hlc::Clock;

    /// When the made-up work was made, and when it's edited after.
    const MADE: u64 = 1_700_000_000_000;

    fn stamp(ms: u64, node: &str) -> String {
        let node = node.to_owned();
        let counter = 0;
        Hlc { ms, counter, node }.to_string()
    }

    fn change(id: &str, field: &str, value: Value, ms: u64) -> Change {
        Change {
            entity: "task".into(),
            id: id.into(),
            field: field.into(),
            value,
            hlc: stamp(ms, "mac"),
        }
    }

    fn push(c: &mut Connection, changes: &[Change]) -> Vec<Outcome> {
        let tx = c.transaction().unwrap();
        let mut clock = Clock::new(SERVER_NODE);
        let me = Author::user("me");
        let out = changes
            .iter()
            .map(|c| apply_remote(&tx, &mut clock, &me, "mac", c, MADE + 1_000_000).unwrap())
            .collect();
        tx.commit().unwrap();
        out
    }

    /// Made-up work as it stood before the move, each field logged as a
    /// device would have.
    fn before() -> Connection {
        let mut c = Connection::open_in_memory().unwrap();
        migrate_to(&mut c, 49).unwrap();
        c.execute_batch(
            "INSERT INTO spaces (id, name, state, created_at, updated_at) VALUES
                 ('home', 'Home', 'active', 0, 0), ('fun', 'Fun', 'active', 0, 0),
                 ('old', 'Old job', 'archived', 0, 0);
             INSERT INTO topics (id, name, archived_at, deleted, created_at, updated_at) VALUES
                 ('shed', 'Shed', NULL, 0, 0, 0), ('car', 'Car', 700, 0, 0, 0),
                 ('lake', 'Lake', NULL, 1, 0, 0);",
        )
        .unwrap();
        let mut n = 0;
        let mut task = |id: &str, fields: Value| {
            n += 1;
            let ms = MADE + n;
            c.execute(
                "INSERT INTO tasks (id, short_id, created_at, updated_at) VALUES (?1, ?1, ?2, ?2)",
                params![id, ms as i64],
            )
            .unwrap();
            for (field, value) in fields.as_object().unwrap() {
                let sql: rusqlite::types::Value = match value {
                    Value::Null => rusqlite::types::Value::Null,
                    Value::Bool(b) => i64::from(*b).into(),
                    Value::Number(n) => n.as_i64().into(),
                    v => v.as_str().unwrap().to_owned().into(),
                };
                c.execute(
                    &format!("UPDATE tasks SET {field} = ?1 WHERE id = ?2"),
                    params![sql, id],
                )
                .unwrap();
                c.execute(
                    "INSERT INTO changes (entity, entity_id, field, value, hlc, client_id)
                     VALUES ('task', ?1, ?2, ?3, ?4, 'mac')",
                    params![id, field, value.to_string(), stamp(ms, "mac")],
                )
                .unwrap();
            }
        };
        let todo = |more: Value| {
            let mut all = json!({"title": "x", "status": "todo", "parent_id": null, "topic_id": null,
                                 "archived_at": null, "deleted": false});
            all.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            all
        };
        task(
            "roof",
            todo(json!({"title": "Fix the roof", "topic_id": "shed"})),
        );
        task(
            "z-felt",
            todo(
                json!({"title": "Buy felt", "parent_id": "roof", "topic_id": "shed", "status": "done"}),
            ),
        );
        task(
            "a-nails",
            todo(json!({"title": "Buy nails", "parent_id": "roof"})),
        );
        task(
            "ladder",
            todo(json!({"title": "Borrow a ladder", "parent_id": "roof", "topic_id": "shed"})),
        );
        task(
            "old-try",
            todo(json!({"title": "Patch it", "parent_id": "roof", "deleted": true})),
        );
        // An archived task, one part archived with it and one by itself.
        task(
            "trip",
            todo(json!({"title": "Plan the trip", "archived_at": 500, "space_id": "fun"})),
        );
        task(
            "tickets",
            todo(json!({"title": "Buy tickets", "parent_id": "trip"})),
        );
        task(
            "map",
            todo(
                json!({"title": "Buy a map", "parent_id": "trip", "archived_at": 400, "space_id": "home"}),
            ),
        );
        // A task whose topic is closed: one part in it, one elsewhere.
        task(
            "tyres",
            todo(json!({"title": "Change the tyres", "topic_id": "car"})),
        );
        task(
            "jack",
            todo(json!({"title": "Find the jack", "parent_id": "tyres"})),
        );
        task(
            "bolts",
            todo(json!({"title": "Clean the bolts", "parent_id": "tyres", "topic_id": "shed"})),
        );
        // A task in a closed space, with a part in an open one.
        task(
            "desk",
            todo(json!({"title": "Clear the desk", "space_id": "old"})),
        );
        let plant = json!({"title": "Move the plant", "parent_id": "desk", "space_id": "home"});
        task("plant", todo(plant));
        // What a deleted topic held, and one part that was kept.
        let boat = json!({"title": "Sell the boat", "topic_id": "lake", "deleted": true});
        task("boat", todo(boat));
        let sail = json!({"title": "Fold the sail", "parent_id": "boat", "deleted": true});
        task("sail", todo(sail));
        task(
            "oars",
            todo(json!({"title": "Oil the oars", "parent_id": "boat"})),
        );
        c.execute_batch(&format!(
            "INSERT INTO spaceitems (id, task_id, space_id, created_at, updated_at)
                 VALUES ('i', 'trip', 'home', 0, 0);
             INSERT INTO links (id, from_id, to_id, kind, created_at, updated_at) VALUES
                 ('b', 'ladder', 'roof', 'blocks', 0, 0), ('s', 'trip', 'roof', 'source', 0, 0);
             INSERT INTO links (id, from_id, to_id, kind, deleted, created_at, updated_at)
                 VALUES ('{}', 'a-nails', 'roof', 'relates', 1, 0, 0);
             INSERT INTO changes (entity, entity_id, field, value, hlc, client_id)
                 VALUES ('link', '{0}', 'deleted', 'true', '{}', 'mac');",
            link_id("a-nails", "roof", "relates"),
            stamp(MADE + 50, "mac"),
        ))
        .unwrap();
        c
    }

    /// What a task is linked to, as `role title`, in the order it's shown.
    fn links(c: &Connection, id: &str) -> Vec<String> {
        let links = crate::links::of_task(c, id).unwrap();
        links
            .iter()
            .map(|l| {
                let (role, title) = (l["role"].as_str(), l["task"]["title"].as_str());
                format!("{} {}", role.unwrap(), title.unwrap())
            })
            .collect()
    }

    fn cell(c: &Connection, id: &str, field: &str) -> Value {
        c.query_row(
            &format!("SELECT json_array({field}) FROM tasks WHERE id = ?1"),
            [id],
            |r| r.get::<_, String>(0),
        )
        .map(|text| serde_json::from_str::<Value>(&text).unwrap()[0].clone())
        .unwrap()
    }

    fn logged(c: &Connection, entity: &str, id: &str, field: &str) -> Option<(Value, String)> {
        c.query_row(
            "SELECT value, hlc FROM changes WHERE entity = ?1 AND entity_id = ?2 AND field = ?3",
            [entity, id, field],
            |r| Ok((r.get::<_, String>(0)?, r.get(1)?)),
        )
        .optional()
        .unwrap()
        .map(|(v, hlc)| (serde_json::from_str(&v).unwrap(), hlc))
    }

    #[test]
    fn subtasks_become_related_tasks_and_nothing_is_lost() {
        let mut c = before();
        let count = |c: &Connection| -> i64 {
            c.query_row("SELECT count(*) FROM tasks", [], |r| r.get(0))
                .unwrap()
        };
        let all = count(&c);
        let said = migrate_to(&mut c, 50).unwrap();
        assert_eq!(
            said,
            [
                "9 subtasks are tasks of their own now, each related to the task it was under",
                "1 of them was linked to it already, and that link stays as it was",
                "3 of them were in no topic or space, and went where that task is",
                "3 of them are archived now, as that task is",
                "1 link that said one task led to another reads as related now",
            ]
        );
        assert_eq!(count(&c), all, "no task is gone");
        let under: i64 = c
            .query_row(
                "SELECT count(*) FROM tasks WHERE parent_id IS NOT NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(under, 0);

        // In the order they were made, but for the links there were before.
        let mut roof = links(&c, "roof");
        roof.sort();
        assert_eq!(
            roof,
            [
                "blocked_by Borrow a ladder",
                "relates Buy felt",
                "relates Buy nails",
                "relates Plan the trip",
            ]
        );
        assert_eq!(
            links(&c, "trip"),
            [
                "relates Fix the roof",
                "relates Buy tickets",
                "relates Buy a map"
            ]
        );
        assert_eq!(cell(&c, "z-felt", "status"), "done");

        // One with no home goes where its parent is; the others stay.
        assert_eq!(cell(&c, "a-nails", "topic_id"), "shed");
        assert_eq!(cell(&c, "jack", "topic_id"), "car");
        assert_eq!(cell(&c, "tickets", "space_id"), "fun");
        let more: String = c
            .query_row(
                "SELECT space_id FROM spaceitems WHERE task_id = 'tickets'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(more, "home");
        assert_eq!(cell(&c, "map", "space_id"), "home");
        assert_eq!(cell(&c, "sail", "topic_id"), "lake", "for purge-space");
        assert_eq!(
            cell(&c, "oars", "topic_id"),
            Value::Null,
            "that one is gone"
        );

        // What a parent kept out of the lists stays out of them.
        assert_eq!(cell(&c, "tickets", "archived_at"), 500);
        assert_eq!(cell(&c, "map", "archived_at"), 400);
        assert_eq!(cell(&c, "bolts", "archived_at"), 700);
        assert_eq!(
            cell(&c, "jack", "archived_at"),
            Value::Null,
            "its topic is closed"
        );
        assert_eq!(cell(&c, "a-nails", "archived_at"), Value::Null);
        assert_ne!(
            cell(&c, "plant", "archived_at"),
            Value::Null,
            "its space is open"
        );
        assert!(migrate_to(&mut c, 50).unwrap().is_empty(), "it runs once");
    }

    #[test]
    fn devices_take_the_move_and_a_later_edit_made_offline_wins() {
        let mut c = before();
        migrate_to(&mut c, 50).unwrap();
        // Every change sorts after the one a device has, or is one it never had.
        for (id, field) in [
            ("z-felt", "parent_id"),
            ("tickets", "archived_at"),
            ("a-nails", "topic_id"),
        ] {
            let (_, hlc) = logged(&c, "task", id, field).unwrap();
            assert!(hlc.ends_with("-00001-server"), "{id} {field}: {hlc}");
        }
        let link = link_id("tickets", "trip", "relates");
        for (field, value) in [
            ("from_id", json!("tickets")),
            ("to_id", json!("trip")),
            ("kind", json!("relates")),
            ("deleted", json!(false)),
        ] {
            let (now, hlc) = logged(&c, "link", &link, field).unwrap();
            assert_eq!(now, value, "{field}");
            assert_eq!(hlc, stamp(MADE + 7, SERVER_NODE), "as old as the subtask");
        }
        // Taken away once, it's back, since the task was under the other.
        let nails = link_id("a-nails", "roof", "relates");
        let (now, hlc) = logged(&c, "link", &nails, "deleted").unwrap();
        assert_eq!((now, hlc > stamp(MADE + 50, "mac")), (json!(false), true));

        // Edits made offline before the upgrade, which get here after it.
        let edits = [
            change("a-nails", "topic_id", json!("car"), MADE + 60),
            change("z-felt", "title", json!("Buy roofing felt"), MADE + 60),
            change("tickets", "archived_at", Value::Null, MADE + 60),
            change("tickets", "status", json!("done"), MADE + 60),
        ];
        let out = push(&mut c, &edits);
        assert!(
            out.iter().all(|o| matches!(o, Outcome::Accepted)),
            "{out:?}"
        );
        assert_eq!(cell(&c, "a-nails", "topic_id"), "car");
        assert_eq!(cell(&c, "z-felt", "title"), "Buy roofing felt");
        assert_eq!(cell(&c, "tickets", "archived_at"), Value::Null);
        // One older than what the move replaced doesn't.
        let old = change("a-nails", "topic_id", json!("car"), MADE + 1);
        assert!(matches!(push(&mut c, &[old])[0], Outcome::Stale));
    }

    #[test]
    fn a_parent_from_an_old_app_makes_a_related_task() {
        let mut c = before();
        migrate_to(&mut c, 50).unwrap();
        // A subtask made offline in a tab from before the upgrade, one moved
        // under another task there, and one that can't be.
        let late = [
            change("gutter", "title", json!("Clear the gutter"), MADE + 70),
            change("gutter", "status", json!("todo"), MADE + 71),
            change("gutter", "parent_id", json!("roof"), MADE + 72),
            change("jack", "parent_id", json!("roof"), MADE + 73),
            change("roof", "parent_id", json!("roof"), MADE + 74),
            change("map", "parent_id", json!("nowhere"), MADE + 75),
        ];
        let out = push(&mut c, &late);
        assert!(
            out.iter().all(|o| matches!(o, Outcome::Accepted)),
            "{out:?}"
        );
        assert_eq!(links(&c, "gutter"), ["relates Fix the roof"]);
        assert_eq!(
            links(&c, "jack"),
            ["relates Change the tyres", "relates Fix the roof"]
        );
        assert_eq!(links(&c, "map"), ["relates Plan the trip"]);
        for (id, ms) in [("gutter", 72), ("jack", 73), ("roof", 74), ("map", 75)] {
            assert_eq!(cell(&c, id, "parent_id"), Value::Null, "{id}");
            // Stamped after what the tab sent, so it takes it back.
            let (value, hlc) = logged(&c, "task", id, "parent_id").unwrap();
            assert_eq!(value, Value::Null, "{id}");
            assert!(hlc > stamp(MADE + ms, "mac"), "{id}: {hlc}");
        }
        // Sent again, or once they're linked another way, nothing changes.
        let link = link_id("gutter", "roof", "relates");
        let was = logged(&c, "link", &link, "deleted");
        push(&mut c, &late);
        push(
            &mut c,
            &[change("ladder", "parent_id", json!("roof"), MADE + 80)],
        );
        assert_eq!(logged(&c, "link", &link, "deleted"), was);
        assert_eq!(links(&c, "ladder"), ["blocks Fix the roof"]);
        // A link he took away later stays away.
        let gone = Change {
            entity: "link".into(),
            ..change(&link, "deleted", json!(true), MADE + 90)
        };
        push(
            &mut c,
            &[
                gone,
                change("gutter", "parent_id", json!("roof"), MADE + 85),
            ],
        );
        assert!(links(&c, "gutter").is_empty());
    }
}
