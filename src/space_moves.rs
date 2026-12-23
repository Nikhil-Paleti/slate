//! Work that moves as spaces come and go, the way the app does it
//! (web/src/lib/topics.ts): a space deleted with somewhere for its work to
//! go, and a topic made into a space of its own.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

use crate::canvas::{self, Home};
use crate::engine::{Kept, LocalWriter, canvas_id, placement_id};
use crate::error::ApiError;
use crate::model::{Entity, MAX_REMOVED, moves_with_space};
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
/// None. The space keeps what this changed, for [`restore_in`].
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
    w.keep_changes();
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
    let changes: Vec<Value> = w
        .kept_changes()
        .into_iter()
        .filter(|k| moves_with_space(k.entity, &k.field))
        .map(|k| json!([k.entity.as_str(), k.id, k.field, k.was, k.now]))
        .collect();
    let kept = match changes.len() {
        0..=MAX_REMOVED => json!(changes),
        _ => Value::Null,
    };
    w.set(Entity::Space, space, "removed", kept)?;
    delete(w, Entity::Space, space)?;
    Ok(done)
}

/// What came back with a space.
#[derive(Debug, Default, PartialEq)]
pub struct Restored {
    pub topics: usize,
    pub tasks: usize,
    pub habits: usize,
    /// Names of what was in it and now lives elsewhere: moved again since the
    /// delete, so left where it is.
    pub left: Vec<String>,
}

/// The topic, task or habit a kept change is about: its own row, or the one a
/// space item or a place on a canvas belongs to.
fn owner(c: &Connection, k: &Kept) -> rusqlite::Result<Option<(Entity, String)>> {
    let of = |sql: &str| -> rusqlite::Result<(Option<String>, Option<String>)> {
        Ok(c.query_row(sql, [&k.id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?
            .unwrap_or_default())
    };
    let (topic, task) = match k.entity {
        Entity::SpaceItem => of("SELECT topic_id, task_id FROM spaceitems WHERE id = ?1")?,
        Entity::Placement => of("SELECT NULL, task_id FROM placements WHERE id = ?1")?,
        entity => return Ok(Some((entity, k.id.clone()))),
    };
    let topic = topic.map(|id| (Entity::Topic, id));
    Ok(topic.or(task.map(|id| (Entity::Task, id))))
}

/// Brings a deleted space back inside an open write, with what its delete
/// moved or deleted, as it was before. A topic, task or habit that was moved,
/// deleted or brought back since is left as it is; other edits to it stay
/// either way. The app does the same (`restoreSpace` in
/// web/src/lib/topics.ts). One deleted before slate kept its changes comes
/// back with what still points at it.
pub fn restore_in(w: &mut LocalWriter<'_>, space: &str) -> anyhow::Result<Restored> {
    let removed: Option<Option<String>> = w
        .tx()
        .query_row(
            "SELECT removed FROM spaces WHERE id = ?1 AND deleted = 1",
            [space],
            |r| r.get(0),
        )
        .optional()?;
    let Some(removed) = removed else {
        return Err(ApiError::BadRequest("that space isn't deleted".into()).into());
    };
    let at = w.now(Entity::Space, space, "deleted")?.map(|(_, hlc)| hlc);
    w.set(Entity::Space, space, "deleted", json!(false))?;

    let mut works: Vec<((Entity, String), Vec<Kept>)> = Vec::new();
    let mut place: HashMap<(Entity, String), usize> = HashMap::new();
    let list: Vec<(String, String, String, Value, Value)> =
        serde_json::from_str(removed.as_deref().unwrap_or("[]"))?;
    for (entity, id, field, was, now) in list {
        let Some(entity) = Entity::parse(&entity) else {
            continue;
        };
        let k = Kept {
            entity,
            id,
            field,
            was,
            now,
        };
        let Some(owner) = owner(w.tx(), &k)? else {
            continue;
        };
        let n = *place.entry(owner.clone()).or_insert(works.len());
        if n == works.len() {
            works.push((owner, Vec::new()));
        }
        works[n].1.push(k);
    }

    let mut done = Restored::default();
    // The last first, so a task is back in no space of its own before it's
    // back in its topic.
    for ((entity, id), kept) in works.iter().rev() {
        let mut same = true;
        for k in kept {
            // Work deleted again since, after it was brought back by itself,
            // was meant to go: the clock tells.
            let work = matches!(k.entity, Entity::Topic | Entity::Task) && k.field == "deleted";
            same &= w
                .now(k.entity, &k.id, &k.field)?
                .is_some_and(|(value, hlc)| value == k.now && (!work || at.as_ref() >= Some(&hlc)));
            // Its topic, deleted before the space was, has come back: a task
            // in one has no space of its own.
            if k.entity == Entity::Task && k.field == "space_id" && !k.was.is_null() {
                let in_topic: bool = w.tx().query_row(
                    "SELECT EXISTS (SELECT 1 FROM tasks t JOIN topics p ON p.id = t.topic_id
                     WHERE t.id = ?1 AND p.deleted = 0)",
                    [&k.id],
                    |r| r.get(0),
                )?;
                same &= !in_topic;
            }
        }
        if same {
            for k in kept.iter().rev() {
                w.set(k.entity, &k.id, &k.field, k.was.clone())?;
            }
            match entity {
                Entity::Topic => done.topics += 1,
                Entity::Habit => done.habits += 1,
                _ => done.tasks += 1,
            }
            // It takes its card off the canvas of the space it went to.
            let went = kept
                .iter()
                .find(|k| k.entity == Entity::Task && k.field == "space_id");
            if let Some(to) = went.and_then(|k| k.now.as_str()) {
                let own: bool = w.tx().query_row(
                    &format!(
                        "SELECT coalesce({}, 0) FROM tasks t WHERE t.id = ?2",
                        task_own("t", "?1")
                    ),
                    [to, id],
                    |r| r.get(0),
                )?;
                if !own {
                    canvas::unplace_in(w, &canvas_id(to), id)?;
                }
            }
        }
    }
    for ((entity, id), _) in &works {
        let (name, inside) = match entity {
            Entity::Topic => ("name", topic_in("t", "?1")),
            Entity::Task => ("title", space_items::task_in("t", "?1")),
            _ => ("name", "t.space_id = ?1".into()),
        };
        let away: Option<String> = w
            .tx()
            .query_row(
                &format!(
                    "SELECT t.{name} FROM {} t WHERE t.id = ?2 AND t.deleted = 0
                       AND NOT coalesce({inside}, 0)",
                    entity.table()
                ),
                [space, id],
                |r| r.get(0),
            )
            .optional()?;
        done.left.extend(away);
    }
    w.set(Entity::Space, space, "removed", Value::Null)?;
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
