//! Where the work went: what was done, and the time spent, by space and
//! then topic. Work counts in its main space alone, so nothing counts twice.

use std::collections::{BTreeMap, HashMap};

use rusqlite::Connection;
use rusqlite::types::Value as Sql;
use serde_json::{Value, json};

use super::Days;
use super::work::Work;
use crate::space_items;

/// Where a piece of work lives: its main space (src/space_items.rs) and its
/// topic.
type Home = (Option<String>, Option<String>);

#[derive(Default)]
struct Group {
    done: Vec<Value>,
    worked_on: Vec<Value>,
    canceled: usize,
    time_ms: i64,
    finished_at: Option<i64>,
}

/// What was finished in the period.
#[derive(Default)]
pub struct Found {
    pub done: usize,
    pub done_by_agents: usize,
    pub canceled: usize,
    pub topics_finished: usize,
    pub spaces: Vec<Value>,
}

/// The period's work by space and topic. `time` is the time spent in it on
/// each task, by id.
pub fn places(
    c: &Connection,
    work: &HashMap<String, Work>,
    time: &HashMap<String, i64>,
    days: &Days,
    only: Option<&[String]>,
) -> rusqlite::Result<Found> {
    let mut here: Vec<&Work> = work
        .values()
        .filter(|w| {
            let closed = !w.note && (w.done_at().is_some() || w.canceled());
            time.contains_key(&w.id) || (closed && w.closed_at.is_some_and(|at| days.holds(at)))
        })
        .collect();
    here.sort_by_key(|w| (w.closed_at.unwrap_or(i64::MAX), w.id.clone()));
    let homes = homes(c, &here, only)?;
    let mut out = Found::default();
    let mut groups: BTreeMap<Home, Group> = BTreeMap::new();
    for w in here {
        let group = groups
            .entry(homes.get(&w.id).cloned().unwrap_or_default())
            .or_default();
        let ms = time.get(&w.id).copied().unwrap_or(0);
        group.time_ms += ms;
        let mut item = w.named();
        item["time_ms"] = ms.into();
        if w.done_at().is_some_and(|at| days.holds(at)) {
            out.done += 1;
            if let Some(agent) = &w.set_by {
                out.done_by_agents += 1;
                item["agent"] = agent.as_str().into();
            }
            group.done.push(item);
        } else if w.canceled() && w.closed_at.is_some_and(|at| days.holds(at)) {
            out.canceled += 1;
            group.canceled += 1;
        } else {
            group.worked_on.push(item);
        }
    }
    // Topics finished in the period, even with nothing else in it.
    for (id, space, at) in finished_topics(c, days, only)? {
        out.topics_finished += 1;
        groups.entry((space, Some(id))).or_default().finished_at = Some(at);
    }

    let mut by_space: BTreeMap<Option<String>, Vec<(Option<String>, Group)>> = BTreeMap::new();
    for ((space, topic), group) in groups {
        by_space.entry(space).or_default().push((topic, group));
    }
    let mut spaces = Vec::new();
    for (space, mut topics) in by_space {
        // Most time first, then most done; work with no topic last.
        topics.sort_by_key(|(t, g)| (t.is_none(), -g.time_ms, -(g.done.len() as i64)));
        let done: usize = topics.iter().map(|(_, g)| g.done.len()).sum();
        let ms: i64 = topics.iter().map(|(_, g)| g.time_ms).sum();
        let list = topics
            .into_iter()
            .map(|(topic, g)| {
                let topic = match topic {
                    Some(id) => {
                        let name = name(c, "topics", &id)?;
                        json!({"id": id, "name": name, "finished_at": g.finished_at})
                    }
                    None => Value::Null,
                };
                Ok(json!({
                    "topic": topic,
                    "done": g.done,
                    "worked_on": g.worked_on,
                    "canceled": g.canceled,
                    "time_ms": g.time_ms,
                }))
            })
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let named = match &space {
            Some(id) => json!({"id": id, "name": name(c, "spaces", id)?}),
            None => Value::Null,
        };
        spaces.push((
            (space.is_none(), -ms, -(done as i64)),
            json!({"space": named, "done": done, "time_ms": ms, "topics": list}),
        ));
    }
    spaces.sort_by_key(|(order, _)| *order);
    out.spaces = spaces.into_iter().map(|(_, s)| s).collect();
    Ok(out)
}

fn name(c: &Connection, table: &str, id: &str) -> rusqlite::Result<String> {
    c.query_row(
        &format!("SELECT name FROM {table} WHERE id = ?1"),
        [id],
        |r| r.get(0),
    )
}

/// The home of each of these tasks, by id.
fn homes(
    c: &Connection,
    work: &[&Work],
    only: Option<&[String]>,
) -> rusqlite::Result<HashMap<String, Home>> {
    let ids: Vec<&str> = work.iter().map(|w| w.id.as_str()).collect();
    c.prepare(&format!(
        "SELECT t.id, {all}, p.id FROM tasks t
         LEFT JOIN topics p ON p.id = t.topic_id AND p.deleted = 0 AND (?2 IS NULL OR {seen})
         WHERE t.id IN (SELECT value FROM json_each(?1))",
        all = space_items::task_all("t"),
        seen = space_items::topic_in_any("p", "?2")
    ))?
    .query_map(
        rusqlite::params![json!(ids).to_string(), only.map(|o| json!(o).to_string())],
        |r| {
            Ok((
                r.get(0)?,
                (first_of(&r.get::<_, String>(1)?, only), r.get(2)?),
            ))
        },
    )?
    .collect()
}

/// The main one of these spaces (a JSON list, the main one first), or for an
/// agent limited to some, the first of its own.
fn first_of(spaces: &str, only: Option<&[String]>) -> Option<String> {
    let spaces: Vec<String> = serde_json::from_str(spaces).unwrap_or_default();
    let mut seen = spaces
        .into_iter()
        .filter(|s| only.is_none_or(|o| o.contains(s)));
    seen.next()
}

type FinishedTopic = (String, Option<String>, i64);

fn finished_topics(
    c: &Connection,
    days: &Days,
    only: Option<&[String]>,
) -> rusqlite::Result<Vec<FinishedTopic>> {
    let mut args: Vec<Sql> = vec![days.start.into(), days.end.into()];
    let mut within = String::new();
    if let Some(only) = only {
        args.push(json!(only).to_string().into());
        within = format!(" AND {}", space_items::topic_in_any("i", "?3"));
    }
    c.prepare(&format!(
        "SELECT i.id, {all}, i.closed_at FROM topics i
         WHERE i.deleted = 0 AND i.status = 'done'
           AND i.closed_at >= ?1 AND i.closed_at < ?2{within}",
        all = space_items::topic_all("i")
    ))?
    .query_map(rusqlite::params_from_iter(&args), |r| {
        let spaces: String = r.get(1)?;
        Ok((r.get(0)?, first_of(&spaces, only), r.get(2)?))
    })?
    .collect()
}
