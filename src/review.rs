//! A review of a period: the work finished in it, grouped by interest and
//! then project, with the time tracked in it. Archived work counts like
//! any other; archive only hides.

use std::collections::BTreeMap;

use rusqlite::Connection;
use rusqlite::types::Value as Sql;
use serde_json::{Value, json};

/// Where a piece of work lives, for grouping: its interest (a task in a
/// project takes the project's) and its project.
type Home = (Option<String>, Option<String>);

#[derive(Default)]
struct Group {
    done: Vec<Value>,
    canceled: i64,
    time_ms: i64,
}

/// The review of `[from, to)` (Unix ms), now being `now` for running
/// timers. `space` narrows it to one space and `spaces` to some (an agent
/// limited to them).
pub fn review(
    c: &Connection,
    from: i64,
    to: i64,
    now: i64,
    space: Option<&str>,
    spaces: Option<&[String]>,
) -> rusqlite::Result<Value> {
    let mut args: Vec<Sql> = vec![from.into(), to.into()];
    let mut scope = String::from(" AND coalesce(s.deleted, 0) = 0");
    if let Some(space) = space {
        args.push(space.to_owned().into());
        scope.push_str(&format!(" AND i.space_id = ?{}", args.len()));
    }
    if let Some(spaces) = spaces {
        scope.push_str(" AND i.space_id IN (''");
        for s in spaces {
            args.push(s.clone().into());
            scope.push_str(&format!(",?{}", args.len()));
        }
        scope.push(')');
    }
    let mut groups: BTreeMap<Home, Group> = BTreeMap::new();

    let mut stmt = c.prepare(&format!(
        "SELECT i.id, s.key, i.number, i.title, i.status, i.closed_at, i.project_id,
                coalesce(p.interest_id, i.interest_id)
         FROM tasks i
         LEFT JOIN projects p ON p.id = i.project_id AND p.deleted = 0
         LEFT JOIN spaces s ON s.id = i.space_id
         WHERE i.deleted = 0 AND i.kind = 'task' AND i.status IN ('done', 'canceled')
           AND i.closed_at >= ?1 AND i.closed_at < ?2{scope}
         ORDER BY i.closed_at, i.id"
    ))?;
    let mut rows = stmt.query(rusqlite::params_from_iter(&args))?;
    while let Some(r) = rows.next()? {
        let home: Home = (r.get(7)?, r.get(6)?);
        let group = groups.entry(home).or_default();
        if r.get::<_, String>(4)? == "canceled" {
            group.canceled += 1;
            continue;
        }
        let (key, number): (Option<String>, Option<i64>) = (r.get(1)?, r.get(2)?);
        group.done.push(json!({
            "id": r.get::<_, String>(0)?,
            "identifier": key.zip(number).map(|(k, n)| format!("{k}-{n}")),
            "title": r.get::<_, String>(3)?,
            "closed_at": r.get::<_, i64>(5)?,
        }));
    }

    let mut time_args = args.clone();
    time_args.push(now.into());
    let now_arg = time_args.len();
    let mut stmt = c.prepare(&format!(
        "SELECT i.project_id, coalesce(p.interest_id, i.interest_id),
                sum(max(0, min(coalesce(e.ended_at, ?{now_arg}), ?2) - max(e.started_at, ?1)))
         FROM timeentries e
         JOIN tasks i ON i.id = e.task_id AND i.deleted = 0
         LEFT JOIN projects p ON p.id = i.project_id AND p.deleted = 0
         LEFT JOIN spaces s ON s.id = i.space_id
         WHERE e.deleted = 0 AND e.started_at IS NOT NULL
           AND e.started_at < ?2 AND coalesce(e.ended_at, ?{now_arg}) > ?1{scope}
         GROUP BY 1, 2"
    ))?;
    let mut rows = stmt.query(rusqlite::params_from_iter(&time_args))?;
    while let Some(r) = rows.next()? {
        let ms: i64 = r.get(2)?;
        if ms > 0 {
            groups.entry((r.get(1)?, r.get(0)?)).or_default().time_ms += ms;
        }
    }

    // Projects finished in the period, even with nothing else in it.
    let mut stmt = c.prepare(&format!(
        "SELECT i.id, i.interest_id, i.closed_at FROM projects i
         LEFT JOIN spaces s ON s.id = i.space_id
         WHERE i.deleted = 0 AND i.status = 'done'
           AND i.closed_at >= ?1 AND i.closed_at < ?2{scope}"
    ))?;
    let finished: BTreeMap<String, i64> = stmt
        .query_map(rusqlite::params_from_iter(&args), |r| {
            Ok((
                (r.get::<_, Option<String>>(1)?, r.get::<_, String>(0)?),
                r.get(2)?,
            ))
        })?
        .map(|r| {
            r.map(|((interest, id), at)| {
                groups.entry((interest, Some(id.clone()))).or_default();
                (id, at)
            })
        })
        .collect::<Result<_, _>>()?;

    let name = |table: &str, id: &str| -> rusqlite::Result<String> {
        c.query_row(
            &format!("SELECT name FROM {table} WHERE id = ?1"),
            [id],
            |r| r.get(0),
        )
    };
    let (mut done, mut canceled, mut time_ms) = (0, 0, 0);
    let mut by_interest: BTreeMap<Option<String>, Vec<(Option<String>, Group)>> = BTreeMap::new();
    for ((interest, project), group) in groups {
        done += group.done.len();
        canceled += group.canceled;
        time_ms += group.time_ms;
        by_interest
            .entry(interest)
            .or_default()
            .push((project, group));
    }
    let mut out = Vec::new();
    for (interest, projects) in by_interest {
        let mut list = Vec::new();
        let (mut i_done, mut i_time) = (0, 0);
        for (project, g) in projects {
            i_done += g.done.len();
            i_time += g.time_ms;
            let project = match &project {
                Some(id) => json!({
                    "id": id,
                    "name": name("projects", id)?,
                    "finished_at": finished.get(id),
                }),
                None => Value::Null,
            };
            list.push(json!({
                "project": project,
                "done": g.done,
                "canceled": g.canceled,
                "time_ms": g.time_ms,
            }));
        }
        // Most time first, then most done; work with no project last.
        list.sort_by_key(|g| {
            (
                g["project"].is_null(),
                -g["time_ms"].as_i64().unwrap_or(0),
                -(g["done"].as_array().map_or(0, Vec::len) as i64),
            )
        });
        let interest = match &interest {
            Some(id) => json!({"id": id, "name": name("interests", id)?}),
            None => Value::Null,
        };
        out.push(json!({
            "interest": interest,
            "done": i_done,
            "time_ms": i_time,
            "projects": list,
        }));
    }
    out.sort_by_key(|g| {
        (
            g["interest"].is_null(),
            -g["time_ms"].as_i64().unwrap_or(0),
            -g["done"].as_i64().unwrap_or(0),
        )
    });
    Ok(json!({
        "done": done,
        "canceled": canceled,
        "projects_finished": finished.len(),
        "time_ms": time_ms,
        "interests": out,
    }))
}
