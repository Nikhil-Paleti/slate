//! Work that moves as spaces come and go, the way the app does it
//! (web/src/lib/topics.ts): a space deleted with somewhere for its work to
//! go, and a topic made into a space of its own.

use std::collections::HashSet;

use rusqlite::{Connection, params};
use serde_json::{Value, json};

use crate::canvas::{self, Home};
use crate::engine::{LocalWriter, placement_id};
use crate::error::ApiError;
use crate::model::Entity;
use crate::rest::{self, Fields};
use crate::space_items::{self, task_all, task_own, topic_all, topic_in};

/// A live topic or task in a space, with every space it's in, the main one
/// first.
struct Item {
    id: String,
    name: String,
    spaces: Vec<String>,
    /// A task's topic.
    topic: Option<String>,
}

/// What a space holds in no other open space, by name. What another one
/// shows too isn't here: it stays there.
#[derive(Debug, Default, PartialEq)]
pub struct Held {
    pub topics: Vec<String>,
    /// Tasks and notes put right in it, in no topic.
    pub tasks: Vec<String>,
}

fn items(c: &Connection, sql: &str, space: &str) -> rusqlite::Result<Vec<Item>> {
    c.prepare(sql)?
        .query_map([space], |r| {
            Ok(Item {
                id: r.get(0)?,
                name: r.get(1)?,
                spaces: serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or_default(),
                topic: r.get(3)?,
            })
        })?
        .collect()
}

fn topics(c: &Connection, space: &str) -> rusqlite::Result<Vec<Item>> {
    items(
        c,
        &format!(
            "SELECT p.id, p.name, {}, NULL FROM topics p WHERE p.deleted = 0 AND {}
             ORDER BY p.position, p.created_at",
            topic_all("p"),
            topic_in("p", "?1")
        ),
        space,
    )
}

/// Tasks and notes put in the space themselves, not only through a topic.
fn tasks(c: &Connection, space: &str) -> rusqlite::Result<Vec<Item>> {
    items(
        c,
        &format!(
            "SELECT t.id, t.title, {}, (SELECT p.id FROM topics p
                 WHERE p.id = t.topic_id AND p.deleted = 0) FROM tasks t WHERE t.deleted = 0 AND {}
             ORDER BY t.position, t.created_at",
            task_all("t"),
            task_own("t", "?1")
        ),
        space,
    )
}

/// What only this space holds.
pub fn held_by(c: &Connection, space: &str) -> rusqlite::Result<Held> {
    let open: HashSet<String> = c
        .prepare("SELECT id FROM spaces WHERE deleted = 0 AND state <> 'archived'")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let alone = |i: &Item| !i.spaces.iter().any(|s| s != space && open.contains(s));
    Ok(Held {
        topics: topics(c, space)?
            .into_iter()
            .filter(alone)
            .map(|i| i.name)
            .collect(),
        tasks: tasks(c, space)?
            .into_iter()
            .filter(|i| i.topic.is_none() && alone(i))
            .map(|i| i.name)
            .collect(),
    })
}

/// What went where when a space was deleted.
#[derive(Debug, Default, PartialEq)]
pub struct Removed {
    pub moved_topics: usize,
    pub moved_tasks: usize,
    pub deleted_topics: usize,
    pub deleted_tasks: usize,
}

fn delete(w: &mut LocalWriter<'_>, entity: Entity, id: &str) -> anyhow::Result<()> {
    w.set(entity, id, "deleted", json!(true))?;
    Ok(())
}

/// Deletes a space inside an open write. What's in another space too stays
/// there. The rest goes to the space `to`, or is deleted with it when that's
/// None.
pub fn remove_in(
    w: &mut LocalWriter<'_>,
    space: &str,
    to: Option<&str>,
) -> anyhow::Result<Removed> {
    if to == Some(space) {
        return Err(ApiError::BadRequest(
            "a space's work can't move to the space being deleted".into(),
        )
        .into());
    }
    let mut done = Removed::default();
    let mut gone: HashSet<String> = HashSet::new();
    let own_tasks = tasks(w.tx(), space)?;
    // Where an item is after this: the spaces it has left, or `to`.
    let after = |i: &Item| -> Vec<String> {
        let rest: Vec<String> = i.spaces.iter().filter(|s| *s != space).cloned().collect();
        match (rest.is_empty(), to) {
            (true, Some(to)) => vec![to.to_owned()],
            _ => rest,
        }
    };
    for p in topics(w.tx(), space)? {
        let spaces = after(&p);
        if spaces.is_empty() {
            delete(w, Entity::Topic, &p.id)?;
            done.deleted_topics += 1;
            gone.insert(p.id);
            continue;
        }
        done.moved_topics += usize::from(p.spaces.len() == 1);
        space_items::set_in(w, Entity::Topic, &p.id, &spaces)?;
    }
    for topic in &gone {
        let ids: Vec<String> = w
            .tx()
            .prepare("SELECT id FROM tasks WHERE topic_id = ?1 AND deleted = 0")?
            .query_map([topic], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        for id in ids {
            // One that was put in another space too leaves the topic, and
            // stays there.
            let rest: Vec<String> = w
                .tx()
                .prepare(
                    "SELECT x.space_id FROM spaceitems x
                     JOIN spaces s ON s.id = x.space_id AND s.deleted = 0
                     WHERE x.task_id = ?1 AND x.deleted = 0 AND x.space_id <> ?2
                     ORDER BY s.position, s.id",
                )?
                .query_map([id.as_str(), space], |r| r.get(0))?
                .collect::<Result<_, _>>()?;
            if rest.is_empty() {
                delete(w, Entity::Task, &id)?;
                done.deleted_tasks += 1;
            } else {
                w.set(Entity::Task, &id, "topic_id", Value::Null)?;
                space_items::set_in(w, Entity::Task, &id, &rest)?;
            }
        }
    }
    for t in own_tasks {
        match &t.topic {
            Some(topic) if gone.contains(topic) => {}
            // It stays in its topic, whose spaces are settled above.
            Some(_) => {
                let rest: Vec<String> = t.spaces.iter().filter(|s| *s != space).cloned().collect();
                space_items::set_in(w, Entity::Task, &t.id, &rest)?;
            }
            None => {
                let spaces = after(&t);
                if spaces.is_empty() {
                    delete(w, Entity::Task, &t.id)?;
                    done.deleted_tasks += 1;
                    continue;
                }
                done.moved_tasks += usize::from(t.spaces.len() == 1);
                space_items::set_in(w, Entity::Task, &t.id, &spaces)?;
            }
        }
    }
    let habits: Vec<String> = w
        .tx()
        .prepare("SELECT id FROM habits WHERE space_id = ?1 AND deleted = 0")?
        .query_map([space], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    for id in habits {
        w.set(Entity::Habit, &id, "space_id", json!(to))?;
    }
    delete(w, Entity::Space, space)?;
    Ok(done)
}

/// Makes a topic a space of its own inside an open write: its tasks, notes
/// and canvas go right into the space, and the topic goes. Returns the
/// space's id.
pub fn from_topic_in(w: &mut LocalWriter<'_>, topic: &str) -> anyhow::Result<String> {
    let (name, notes, color): (String, String, String) = w.tx().query_row(
        &format!(
            "SELECT p.name, p.description,
                    CASE WHEN p.color <> '' THEN p.color
                         ELSE coalesce((SELECT s.color FROM spaces s WHERE s.id = {}), '') END
             FROM topics p WHERE p.id = ?1 AND p.deleted = 0",
            space_items::topic_main("p")
        ),
        [topic],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let mut f = Fields::new();
    for (field, value) in [
        ("id", json!(w.new_id())),
        ("name", json!(name)),
        ("notes", json!(notes)),
        ("state", json!("active")),
        ("color", json!(color)),
    ] {
        f.insert(field.into(), value);
    }
    let defaults = [
        ("why", json!("")),
        ("icon", json!("")),
        ("position", json!("")),
        ("deleted", json!(false)),
    ];
    let (space, fields) = rest::prepare(f, &defaults, &["name"])?;
    rest::insert_in(w, Entity::Space, &space, fields)?;

    let from = Home::Topic(topic.to_owned()).canvas_id();
    // Each task, where its card is on the topic's canvas, and whether that
    // was taken off.
    let work: Vec<(String, Option<String>, bool)> = w
        .tx()
        .prepare(
            "SELECT t.id, p.rect, coalesce(p.deleted, 0) FROM tasks t
             LEFT JOIN placements p ON p.task_id = t.id AND p.canvas_id = ?2
             WHERE t.topic_id = ?1 AND t.deleted = 0 ORDER BY t.position, t.created_at",
        )?
        .query_map(params![topic, from], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?
        .collect::<Result<_, _>>()?;
    let frames = canvas::frames(w.tx(), &from)?;
    // Out of the topic first: a task in one can't name a space of its own.
    for (id, ..) in &work {
        w.set(Entity::Task, id, "topic_id", Value::Null)?;
        w.set(Entity::Task, id, "space_id", json!(space))?;
    }
    let to = canvas::ensure_in(w, &Home::Space(space.clone()))?;
    for (id, rect, off) in &work {
        let Some(rect) = rect else { continue };
        let at = placement_id(&to, id);
        for (field, value) in [
            ("canvas_id", json!(to)),
            ("task_id", json!(id)),
            ("rect", json!(rect)),
            ("deleted", json!(off)),
        ] {
            w.set(Entity::Placement, &at, field, value)?;
        }
    }
    for frame in frames {
        let id = w.new_id();
        for (field, value) in [
            ("canvas_id", json!(to)),
            ("name", json!(frame.name)),
            ("color", json!(frame.color)),
            ("rect", json!(frame.rect.text())),
            ("lane", json!(frame.lane)),
            ("deleted", json!(false)),
        ] {
            w.set(Entity::Frame, &id, field, value)?;
        }
    }
    delete(w, Entity::Topic, topic)?;
    Ok(space)
}
