//! Tasks that come back: bills every month, trash day every Tuesday. Each
//! turn is a task of its own with the same rule (`repeats`, see
//! `slate_core::repeat`), and stands for one date (`repeat_day`), wherever
//! its day was moved.

use jiff::civil::Date;
use rusqlite::{Connection, OptionalExtension, Transaction};
use serde_json::{Value, json};
use slate_core::dates::add;
use slate_core::repeat::Rule;

use crate::engine::{self, Author, Engine, LocalWriter, SERVER_NODE};
use crate::error::ApiError;
use crate::habits::{habit_day, parse_date, server_zone};
use crate::hlc::Hlc;
use crate::links::link_id;
use crate::model::{Entity, Writer};
use crate::rest::Fields;

/// The date after this turn: past the date it stands for and all of its
/// days, so moving its day doesn't move the rest.
pub fn next_day(
    rule: &Rule,
    repeat_day: Option<&str>,
    do_on: Option<&str>,
    do_until: Option<&str>,
) -> Option<Date> {
    let last = [repeat_day.or(do_on), do_on, do_until]
        .into_iter()
        .flatten()
        .filter_map(parse_date)
        .max()?;
    rule.next(last)
}

/// [`next_day`] of a task as the API shows it. A canceled one doesn't come
/// back, and a note doesn't either.
pub fn next_of(task: &Value) -> Option<String> {
    if matches!(task["status"].as_str(), None | Some("canceled")) {
        return None;
    }
    let rule = Rule::from_json(&task["repeats"])?;
    let day = |f: &str| task[f].as_str();
    next_day(&rule, day("repeat_day"), day("do_on"), day("do_until")).map(|d| d.to_string())
}

/// A task given a rule starts on its own day when that's one of the rule's
/// dates, and else on the first after it, or after today for a day that has
/// passed. With no day it's from today. A rule taken away takes its dates
/// along, and the rule it has already changes nothing.
pub fn start(c: &Connection, id: &str, body: &mut Fields) -> anyhow::Result<()> {
    let Some(given) = body.get("repeats") else {
        return Ok(());
    };
    // A rule slate can't read is refused when it's set.
    let rule = Rule::from_json(given);
    let (now, stored): (Option<String>, Option<String>) = c
        .query_row(
            "SELECT repeats, do_on FROM tasks WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .unwrap_or_default();
    if rule.is_some() && rule == now.as_deref().and_then(read) && !body.contains_key("do_on") {
        body.remove("repeats");
        return Ok(());
    }
    let mut first = Value::Null;
    if let Some(rule) = rule {
        let today = crate::plan::today();
        let day = |v: Option<&Value>| v.and_then(Value::as_str).and_then(parse_date);
        let given = body.contains_key("do_on");
        let from = match given {
            true => day(body.get("do_on")),
            false => stored.as_deref().and_then(parse_date),
        };
        let first_on = match from {
            Some(d) if !given && rule.from(d) != Some(d) => rule.from(d.max(today)),
            from => rule.from(from.unwrap_or(today)),
        };
        if let Some(on) = first_on {
            // Several days sent with it move along.
            if let (Some(from), Some(until)) = (from, day(body.get("do_until"))) {
                let until = add(until, i64::from((on - from).get_days()));
                body.insert("do_until".into(), until.to_string().into());
            }
            first = Value::from(on.to_string());
            body.insert("do_on".into(), first.clone());
        }
    }
    body.insert("repeat_day".into(), first);
    body.insert("missed_on".into(), Value::Null);
    Ok(())
}

/// A rule as the database holds it.
fn read(text: &str) -> Option<Rule> {
    Rule::from_json(&serde_json::from_str(text).ok()?)
}

/// What a turn takes along from the one before it. Its days and its
/// checklist are worked out, and `status` goes last.
const KEPT: [&str; 9] = [
    "topic_id",
    "space_id",
    "title",
    "description",
    "priority",
    "labels",
    "estimate",
    "do_at",
    "position",
];

/// The id of the turn after `task`. It follows from the task's, so ticking
/// it on two devices makes one.
pub fn next_id(task: &str) -> String {
    engine::stable_id("task", &format!("repeat|{task}"))
}

/// Makes the next turn of a repeating task that was just finished, and
/// archives the finished one, or a weekly task would leave 52 a year in the
/// lists. These are slate's own changes, stamped at the tick itself.
pub fn finished(tx: &Transaction<'_>, id: &str, tick: &Hlc) -> anyhow::Result<()> {
    let mut task = fields_of(tx, Entity::Task, id)?;
    late_tick(tx, id, &mut task, tick)?;
    let text = |f: &str| task.get(f).and_then(Value::as_str);
    let over = task.get("deleted") == Some(&Value::Bool(true))
        || task.get("archived_at").is_some_and(|v| !v.is_null());
    let Some(rule) = task.get("repeats").and_then(Rule::from_json) else {
        return Ok(());
    };
    let days = (text("repeat_day"), text("do_on"), text("do_until"));
    let Some(day) = next_day(&rule, days.0, days.1, days.2).filter(|_| !over) else {
        return Ok(());
    };
    let put = |entity, id: &str, field: &str, value: Value| put(tx, entity, id, field, value, tick);
    let next = next_id(id);
    let was = fields_of(tx, Entity::Task, &next)?;
    let there = !was.is_empty()
        && (was.get("deleted") != Some(&Value::Bool(true))
            || was.get("status") == Some(&json!("done")));
    if !there {
        put(Entity::Task, &next, "deleted", false.into())?;
        for field in KEPT {
            let value = task.get(field).cloned().unwrap_or(Value::Null);
            if !value.is_null() || was.contains_key(field) {
                put(Entity::Task, &next, field, value)?;
            }
        }
        let rest = [
            ("repeats", rule.to_json()),
            ("missed_on", Value::Null),
            ("archived_at", Value::Null),
            ("status", "todo".into()),
        ];
        for (field, value) in days_on(&task, day).into_iter().chain(rest) {
            put(Entity::Task, &next, field, value)?;
        }
        copy_parts(tx, id, &next, tick)?;
    }
    put(Entity::Task, id, "archived_at", tick.ms.into())
}

/// The days of a turn that stands for `day`: as many as `task` takes, and due
/// as long after its date.
fn days_on(task: &Fields, day: Date) -> [(&'static str, Value); 4] {
    let text = |f: &str| task.get(f).and_then(Value::as_str);
    let after = |from: Option<&str>, to: Option<&str>| -> Value {
        match (from.and_then(parse_date), to.and_then(parse_date)) {
            (Some(from), Some(to)) => add(day, i64::from((to - from).get_days()))
                .to_string()
                .into(),
            _ => Value::Null,
        }
    };
    let do_on = text("do_on");
    [
        ("do_on", day.to_string().into()),
        ("do_until", after(do_on, text("do_until"))),
        ("due", after(text("repeat_day").or(do_on), text("due"))),
        ("repeat_day", day.to_string().into()),
    ]
}

/// A tick from a device that was offline can come after slate moved the task
/// on. Then it finished the turn of that time: that one gets its days back.
fn late_tick(tx: &Transaction<'_>, id: &str, task: &mut Fields, tick: &Hlc) -> anyhow::Result<()> {
    let day = |f: &str| task.get(f).and_then(Value::as_str).and_then(parse_date);
    let (Some(now), Some(missed)) = (day("repeat_day"), day("missed_on")) else {
        return Ok(());
    };
    let at = jiff::Timestamp::from_millisecond(tick.ms as i64)?;
    let ticked = habit_day(at, server_zone());
    let rule = task.get("repeats").and_then(Rule::from_json);
    let Some(turn) = rule.and_then(|r| r.from(ticked)).filter(|_| ticked < now) else {
        return Ok(());
    };
    let back = days_on(task, turn.min(missed));
    for (field, value) in back.into_iter().chain([("missed_on", Value::Null)]) {
        put(tx, Entity::Task, id, field, value.clone(), tick)?;
        task.insert(field.into(), value);
    }
    Ok(())
}

/// Moves every repeating task whose next date has come to that date, with
/// the last one missed noted on it, so one is never waiting twice. Returns
/// how many moved.
pub fn move_missed(w: &mut LocalWriter<'_>, today: Date) -> anyhow::Result<usize> {
    let open: Vec<String> = w
        .tx()
        .prepare(&format!(
            "SELECT t.id FROM tasks t
             WHERE t.deleted = 0 AND t.repeats IS NOT NULL
               AND t.status IN ('backlog', 'todo', 'in_progress') AND NOT {}
             ORDER BY t.id",
            crate::archive::task_sql("t")
        ))?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut moved = 0;
    for id in open {
        let mut task = fields_of(w.tx(), Entity::Task, &id)?;
        let mut missed = None;
        while let Some(day) = after(&task).filter(|d| *d <= today) {
            let text = |f: &str| task.get(f).and_then(Value::as_str);
            missed = text("repeat_day").or(text("do_on")).map(str::to_owned);
            for (field, value) in days_on(&task, day) {
                task.insert(field.into(), value);
            }
        }
        if missed.is_some() {
            move_to(w, &id, &task, json!(missed))?;
            // Stamped right after the status it had, so a tick from before
            // that a device still has to send isn't lost.
            if task.get("status") == Some(&json!("in_progress")) {
                let first = Hlc {
                    ms: 0,
                    counter: 0,
                    node: SERVER_NODE.into(),
                };
                put(w.tx(), Entity::Task, &id, "status", "todo".into(), &first)?;
            }
            moved += 1;
        }
    }
    Ok(moved)
}

/// Leaves this turn out: the task moves on to its next date.
pub fn skip(w: &mut LocalWriter<'_>, id: &str) -> anyhow::Result<()> {
    let mut task = fields_of(w.tx(), Entity::Task, id)?;
    let status = task.get("status").and_then(Value::as_str);
    let open = matches!(status, Some("backlog" | "todo" | "in_progress"));
    let Some(day) = after(&task).filter(|_| open) else {
        return Err(ApiError::BadRequest(
            "only an open task that repeats can be skipped: give it repeats first".into(),
        )
        .into());
    };
    for (field, value) in days_on(&task, day) {
        task.insert(field.into(), value);
    }
    move_to(w, id, &task, Value::Null)?;
    if task.get("status") == Some(&json!("in_progress")) {
        w.set(Entity::Task, id, "status", "todo".into())?;
    }
    Ok(())
}

/// The date after this turn.
fn after(task: &Fields) -> Option<Date> {
    let text = |f: &str| task.get(f).and_then(Value::as_str);
    let rule = Rule::from_json(task.get("repeats")?)?;
    next_day(&rule, text("repeat_day"), text("do_on"), text("do_until"))
}

/// Writes the days in `task` and unticks its checklist for the new turn.
fn move_to(w: &mut LocalWriter<'_>, id: &str, task: &Fields, missed: Value) -> anyhow::Result<()> {
    for field in ["do_on", "do_until", "due", "repeat_day"] {
        let value = task.get(field).cloned().unwrap_or(Value::Null);
        if w.now(Entity::Task, id, field)?.map_or(Value::Null, |n| n.0) != value {
            w.set(Entity::Task, id, field, value)?;
        }
    }
    w.set(Entity::Task, id, "missed_on", missed)?;
    let ticked: Vec<String> = w
        .tx()
        .prepare_cached(
            "SELECT id FROM checkitems WHERE task_id = ?1 AND deleted = 0 AND done = 1",
        )?
        .query_map([id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    for item in ticked {
        w.set(Entity::CheckItem, &item, "done", false.into())?;
    }
    Ok(())
}

/// Runs [`move_missed`] now, when each day ends and every hour, until the
/// server shuts down. A day ends at 4 AM, as it does for habits, so one he
/// ticks past midnight is still last night's.
pub async fn keep_moving(engine: Engine) {
    let mut closing = engine.closing();
    loop {
        let now = jiff::Timestamp::now();
        let today = habit_day(now, server_zone());
        match engine
            .write(Author::server(), move |w| move_missed(w, today))
            .await
        {
            Ok(0) => {}
            Ok(n) => tracing::info!(moved = n, "moved missed repeating tasks on"),
            Err(e) => tracing::warn!(error = %e, "moving repeating tasks on failed"),
        }
        tokio::select! {
            _ = tokio::time::sleep(wait(jiff::Timestamp::now())) => {}
            _ = closing.changed() => return,
        }
    }
}

/// An hour, or until the day has just ended when that's sooner.
fn wait(now: jiff::Timestamp) -> std::time::Duration {
    let hour = crate::archive::SWEEP_EVERY;
    let today = habit_day(now, server_zone());
    crate::timer::days_ms(today, today).map_or(hour, |(_, end)| {
        let left = (end - now.as_millisecond()).max(0) as u64 + 1000;
        std::time::Duration::from_millis(left).min(hour)
    })
}

/// Whether slate made this task, as the next turn of another.
pub fn made(id: &str) -> bool {
    id.starts_with("task_")
}

/// Takes the next turn back when its task is reopened. If that one was
/// changed since, or finished, it stays, and the reopened one no longer
/// repeats, so there are never two waiting.
pub fn reopened(tx: &Transaction<'_>, id: &str, at: &Hlc) -> anyhow::Result<()> {
    let next = next_id(id);
    let was = fields_of(tx, Entity::Task, &next)?;
    let deleted = was.get("deleted") == Some(&Value::Bool(true));
    let done = was.get("status") == Some(&json!("done"));
    if was.is_empty() || (deleted && !done) {
        return Ok(());
    }
    let touched: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM changes c WHERE c.author <> ?2 AND (
             (c.entity = 'task' AND c.entity_id = ?1)
             OR (c.entity = 'checkitem'
                 AND c.entity_id IN (SELECT id FROM checkitems WHERE task_id = ?1))
             OR (c.entity = 'timeentry'
                 AND c.entity_id IN (SELECT id FROM timeentries WHERE task_id = ?1))
             OR (c.entity = 'link'
                 AND c.entity_id IN (SELECT id FROM links WHERE from_id = ?1 OR to_id = ?1))))",
        [&next, SERVER_NODE],
        |r| r.get(0),
    )?;
    if !touched {
        return put(tx, Entity::Task, &next, "deleted", true.into(), at);
    }
    for field in ["repeats", "repeat_day", "missed_on"] {
        put(tx, Entity::Task, id, field, Value::Null, at)?;
    }
    Ok(())
}

/// Gives the next turn the checklist, unticked, the further spaces, the
/// links to notes and the place on each canvas of the one before it.
fn copy_parts(tx: &Transaction<'_>, from: &str, to: &str, at: &Hlc) -> anyhow::Result<()> {
    let ids = |sql: &str, id: &str| -> rusqlite::Result<Vec<String>> {
        tx.prepare_cached(sql)?
            .query_map([id], |r| r.get(0))?
            .collect()
    };
    let parts = [
        (
            Entity::CheckItem,
            "SELECT id FROM checkitems WHERE task_id = ?1 AND deleted = 0",
        ),
        (
            Entity::SpaceItem,
            "SELECT id FROM spaceitems WHERE task_id = ?1 AND deleted = 0",
        ),
        (
            Entity::Placement,
            "SELECT id FROM placements WHERE task_id = ?1 AND deleted = 0",
        ),
        (
            Entity::Link,
            "SELECT l.id FROM links l
             JOIN tasks n ON n.id = CASE ?1 WHEN l.from_id THEN l.to_id ELSE l.from_id END
             WHERE ?1 IN (l.from_id, l.to_id) AND l.deleted = 0
               AND n.deleted = 0 AND n.status IS NULL",
        ),
    ];
    for (entity, sql) in parts {
        let mut kept = Vec::new();
        for part in ids(sql, from)? {
            let mut fields = fields_of(tx, entity, &part)?;
            let text = |f: &str| {
                let value = fields.get(f).and_then(Value::as_str);
                value.unwrap_or_default().to_owned()
            };
            let id = match entity {
                Entity::CheckItem => engine::stable_id("checkitem", &format!("repeat|{part}")),
                Entity::SpaceItem => engine::space_item_id(to, &text("space_id")),
                Entity::Placement => engine::placement_id(&text("canvas_id"), to),
                _ => {
                    let (one, other) = (text("from_id"), text("to_id"));
                    let note = if one == from { other } else { one };
                    fields.insert("from_id".into(), to.min(note.as_str()).into());
                    fields.insert("to_id".into(), to.max(note.as_str()).into());
                    fields.insert("kind".into(), "relates".into());
                    link_id(to, &note, "relates")
                }
            };
            if entity == Entity::CheckItem {
                fields.insert("done".into(), false.into());
            }
            if fields.contains_key("task_id") {
                fields.insert("task_id".into(), to.into());
            }
            fields.insert("deleted".into(), false.into());
            for (field, value) in fields {
                put(tx, entity, &id, &field, value, at)?;
            }
            kept.push(id);
        }
        // What an earlier copy had that this one doesn't.
        for id in ids(sql, to)? {
            if !kept.contains(&id) {
                put(tx, entity, &id, "deleted", true.into(), at)?;
            }
        }
    }
    Ok(())
}

/// Every field set on a row, as devices have them.
fn fields_of(tx: &Transaction<'_>, entity: Entity, id: &str) -> anyhow::Result<Fields> {
    let mut stmt =
        tx.prepare_cached("SELECT field, value FROM changes WHERE entity = ?1 AND entity_id = ?2")?;
    let rows = stmt.query_map([entity.as_str(), id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    let mut fields = Fields::new();
    for row in rows {
        let (field, value) = row?;
        fields.insert(field, serde_json::from_str(&value)?);
    }
    Ok(fields)
}

/// Sets a field as slate, stamped at the change it follows from, or right
/// after what's there when that is newer.
fn put(
    tx: &Transaction<'_>,
    entity: Entity,
    id: &str,
    field: &str,
    value: Value,
    after: &Hlc,
) -> anyhow::Result<()> {
    let had: Option<String> = tx
        .prepare_cached(
            "SELECT hlc FROM changes WHERE entity = ?1 AND entity_id = ?2 AND field = ?3",
        )?
        .query_row([entity.as_str(), id, field], |r| r.get(0))
        .optional()?;
    let mut at = Hlc {
        ms: after.ms,
        counter: after.counter,
        node: SERVER_NODE.into(),
    };
    if let Some(had) = had.and_then(|h| h.parse::<Hlc>().ok())
        && had >= at
    {
        at = had.just_after(SERVER_NODE);
    }
    let who = (Writer::Server, &Author::server());
    // A value turned away is never in the way of the change it follows from.
    let out = engine::apply(tx, entity, id, field, &value, &at, who)?;
    if let engine::Outcome::Rejected(r) = out {
        tracing::warn!(id, field, reason = %r, "not repeated");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{move_missed, next_id, wait};
    use crate::engine::Author;
    use crate::habits::{habit_day, parse_date, server_zone};
    use crate::hlc::Hlc;
    use crate::testutil::TestApp;
    use axum::http::{Method, StatusCode};
    use serde_json::{Value, json};
    use slate_core::dates::add;

    async fn patch(app: &TestApp, id: &str, body: Value) -> Value {
        let uri = format!("/api/v2/tasks/{id}");
        let (status, out) = app.request(Method::PATCH, &uri, Some(body)).await;
        assert_eq!(status, StatusCode::OK, "{out}");
        out
    }

    fn days(t: &Value) -> [&Value; 3] {
        [&t["do_on"], &t["repeat_day"], &t["next_on"]]
    }

    #[tokio::test]
    async fn a_repeat_starts_on_its_first_date() {
        let app = TestApp::new().await;
        let add = |body: Value| {
            let mut task = json!({"title": "Trash", "estimate": 10, "do_on": "2099-12-24"});
            task.as_object_mut()
                .unwrap()
                .extend(body.as_object().unwrap().clone());
            app.post("/api/v2/tasks", task)
        };
        // 2099-12-24 is a Thursday.
        let (status, t) = add(json!({"repeats": {"every": "week", "days": [5, 2]}})).await;
        assert_eq!(status, StatusCode::CREATED, "{t}");
        assert_eq!(t["repeats"], json!({"every": "week", "days": [2, 5]}));
        assert_eq!(days(&t), ["2099-12-25", "2099-12-25", "2099-12-29"]);
        let (_, t) = add(json!({"repeats": {"every": "month", "day": 24}})).await;
        assert_eq!(days(&t), ["2099-12-24", "2099-12-24", "2100-01-24"]);
        let (_, t) = add(json!({"repeats": {"every": "year", "month": 2, "day": 29}})).await;
        assert_eq!(days(&t), ["2100-02-28", "2100-02-28", "2101-02-28"]);
        let (_, t) =
            add(json!({"do_until": "2099-12-25", "repeats": {"every": "month", "day": 1}})).await;
        assert_eq!(
            (&t["do_on"], &t["do_until"]),
            (&json!("2100-01-01"), &json!("2100-01-02"))
        );
        let (status, _) = add(json!({"repeats": {"every": "month", "day": 32}})).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

        // One that takes several days keeps them, and the next is after the last.
        let (_, t) = add(json!({"do_until": "2099-12-26"})).await;
        let id = t["id"].as_str().unwrap();
        let rule = json!({"every": "week", "days": [1, 2]});
        let t = patch(&app, id, json!({"repeats": rule.clone()})).await;
        assert_eq!(days(&t), ["2099-12-28", "2099-12-28", "2100-01-04"]);
        assert_eq!(t["do_until"], "2099-12-30");
        // Moving its day leaves the rest where they were.
        let t = patch(&app, id, json!({"do_on": "2099-12-21"})).await;
        assert_eq!(days(&t), ["2099-12-21", "2099-12-28", "2099-12-29"]);
        // The rule it has already changes nothing.
        let t = patch(&app, id, json!({"repeats": rule})).await;
        assert_eq!(days(&t), ["2099-12-21", "2099-12-28", "2099-12-29"]);
        let t = patch(&app, id, json!({"status": "done"})).await;
        assert_eq!(t["next_on"], "2099-12-29");
        let t = patch(&app, id, json!({"repeats": null})).await;
        assert_eq!(days(&t), [&json!("2099-12-21"), &json!(null), &json!(null)]);
    }

    #[tokio::test]
    async fn a_day_that_has_passed_starts_from_today() {
        let app = TestApp::new().await;
        let today = crate::plan::today().to_string();
        let old = json!({"id": "t", "title": "Trash", "estimate": 10, "do_on": "2020-01-01"});
        app.post("/api/v2/tasks", old).await;
        // It's one of the rule's dates, so it's late.
        let t = patch(&app, "t", json!({"repeats": {"every": "month", "day": 1}})).await;
        assert_eq!(days(&t)[0], "2020-01-01");
        let t = patch(
            &app,
            "t",
            json!({"repeats": {"every": "week", "days": [1]}}),
        )
        .await;
        assert!(t["do_on"].as_str().unwrap() >= today.as_str(), "{t}");
        // A note takes one too, and has no day of its own yet.
        let rule = json!({"every": "week", "days": [1, 2, 3, 4, 5, 6, 7]});
        let note = json!({"title": "Stretch", "status": null, "repeats": rule});
        let (status, t) = app.post("/api/v2/tasks", note).await;
        assert_eq!(status, StatusCode::CREATED, "{t}");
        assert_eq!(days(&t), [&json!(today), &json!(today), &json!(null)]);
    }

    /// A push from a device, each change stamped `ago` ms before now.
    async fn push(app: &TestApp, device: &str, changes: &[(&str, &str, &str, Value, u64)]) {
        let now = crate::hlc::wall_ms();
        let changes: Vec<Value> = changes
            .iter()
            .map(|(entity, id, field, value, ago)| {
                let hlc = Hlc {
                    ms: now - ago,
                    counter: 0,
                    node: device.into(),
                }
                .to_string();
                json!({"entity": entity, "id": id, "field": field, "value": value, "hlc": hlc})
            })
            .collect();
        let body = json!({"client_id": device, "changes": changes});
        let (status, out) = app.post("/api/v2/sync/push", body).await;
        assert!(status.is_success(), "{out}");
        for r in out["results"].as_array().unwrap() {
            assert_ne!(r["result"], "rejected", "{out}");
        }
    }

    /// The trash, every Tuesday, made on the mac a minute ago.
    async fn trash(app: &TestApp) {
        let set = |field, value| ("task", "trash", field, value, 60_000);
        let rule = json!({"every": "week", "days": [2]});
        let fields = [
            set("title", json!("Trash")),
            set("estimate", json!(10)),
            set("do_on", json!("2099-12-22")),
            set("repeat_day", json!("2099-12-22")),
            set("repeats", rule),
            set("status", json!("todo")),
        ];
        push(app, "mac", &fields).await;
    }

    async fn task(app: &TestApp, id: &str) -> Option<Value> {
        let (status, t) = app.get(&format!("/api/v2/tasks/{id}")).await;
        (status == StatusCode::OK).then_some(t)
    }

    /// The day and status of every task that's there, oldest day first.
    async fn turns(app: &TestApp) -> Vec<String> {
        app.engine
            .db
            .call(|c| {
                Ok(c.prepare(
                    "SELECT do_on || ' ' || coalesce(status, 'note') || iif(archived_at IS NULL, '', ' archived')
                        || iif(repeats IS NULL, ' once', '')
                     FROM tasks WHERE deleted = 0 ORDER BY do_on",
                )?
                .query_map([], |r| r.get(0))?
                .collect::<Result<_, _>>()?)
            })
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn finishing_a_turn_makes_the_next_and_archives_it() {
        let app = TestApp::new().await;
        app.space("home").await;
        app.space("money").await;
        let (_, topic) = app
            .post(
                "/api/v2/topics",
                json!({"name": "House", "space_id": "home"}),
            )
            .await;
        for (id, more) in [
            ("note", json!({"status": null})),
            ("other", json!({"estimate": 5, "do_on": "2099-12-01"})),
        ] {
            let mut body = json!({"id": id, "title": id});
            body.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            let (status, out) = app.post("/api/v2/tasks", body).await;
            assert_eq!(status, StatusCode::CREATED, "{out}");
        }
        let (status, t) = app
            .post(
                "/api/v2/tasks",
                json!({
                    "id": "bills", "title": "Pay the bills", "description": "All of them",
                    "topic_id": topic["id"], "priority": 2, "estimate": 45, "labels": [],
                    "do_on": "2100-01-31", "do_until": "2100-02-01", "do_at": "09:00",
                    "due": "2100-02-02", "repeats": {"every": "month", "day": 31},
                }),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{t}");
        push(
            &app,
            "mac",
            &[
                ("checkitem", "rent", "task_id", json!("bills"), 9),
                ("checkitem", "rent", "text", json!("Rent"), 9),
                ("checkitem", "rent", "position", json!("a"), 9),
                ("checkitem", "rent", "done", json!(true), 9),
                ("checkitem", "gone", "task_id", json!("bills"), 9),
                ("checkitem", "gone", "deleted", json!(true), 9),
            ],
        )
        .await;
        for (to, kind) in [("note", "relates"), ("other", "blocks")] {
            let link = json!({"from": "bills", "to": to, "kind": kind});
            let (status, out) = app.post("/api/v2/links", link).await;
            assert!(status.is_success(), "{out}");
        }
        app.engine
            .write(Author::user("dev"), |w| {
                crate::canvas::place_at_home_in(w, "bills")
            })
            .await
            .unwrap();

        // Moved a day earlier and renamed in the change that finishes it.
        let done = json!({"title": "Pay all bills", "do_on": "2100-01-30", "status": "done"});
        let t = patch(&app, "bills", done).await;
        assert_eq!(t["next_on"], "2100-02-28");
        assert_eq!(t["archived"], true);

        let next = task(&app, &next_id("bills")).await.unwrap();
        for (field, value) in [
            ("title", json!("Pay all bills")),
            ("description", json!("All of them")),
            ("topic_id", topic["id"].clone()),
            ("priority", json!(2)),
            ("estimate", json!(45)),
            ("status", json!("todo")),
            ("do_on", json!("2100-02-28")),
            ("do_until", json!("2100-03-01")),
            ("do_at", json!("09:00")),
            ("due", json!("2100-03-02")),
            ("repeats", json!({"every": "month", "day": 31})),
            ("repeat_day", json!("2100-02-28")),
            ("next_on", json!("2100-03-31")),
            ("archived", json!(false)),
        ] {
            assert_eq!(next[field], value, "{field}");
        }
        assert!(next["short_id"].is_string());
        let c = app
            .engine
            .db
            .call(|c| {
                let next = next_id("bills");
                let all = |sql: &str| -> rusqlite::Result<Vec<String>> {
                    c.prepare(sql)?.query_map([&next], |r| r.get(0))?.collect()
                };
                Ok([
                    all("SELECT text || done || position FROM checkitems WHERE task_id = ?1")?,
                    all("SELECT iif(from_id = ?1, to_id, from_id) || kind FROM links
                         WHERE ?1 IN (from_id, to_id)")?,
                    all("SELECT p.canvas_id || p.rect FROM placements p WHERE p.task_id = ?1")?,
                    all("SELECT p.canvas_id || p.rect FROM placements p
                         WHERE ?1 <> '' AND p.task_id = 'bills'")?,
                    // slate made it: nobody's work, and nothing an agent did.
                    all("SELECT field FROM task_activity WHERE task_id = ?1")?,
                    all("SELECT field FROM agent_changes WHERE task_id = ?1")?,
                ])
            })
            .await
            .unwrap();
        assert_eq!(c[0], ["Rent0a"]);
        assert_eq!(c[1], ["noterelates"]);
        assert_eq!(c[2].len(), 1);
        assert_eq!(c[2], c[3]);
        assert_eq!(c[4].len() + c[5].len(), 0);
    }

    #[tokio::test]
    async fn a_task_in_spaces_comes_back_in_them() {
        let app = TestApp::new().await;
        app.space("home").await;
        app.space("money").await;
        let rule = json!({"every": "year", "month": 4, "day": 15});
        let body = json!({"id": "tax", "title": "Taxes", "estimate": 60, "do_on": "2099-04-15",
            "spaces": ["money", "home"], "repeats": rule});
        let (status, out) = app.post("/api/v2/tasks", body).await;
        assert_eq!(status, StatusCode::CREATED, "{out}");
        patch(&app, "tax", json!({"status": "done"})).await;
        let next = task(&app, &next_id("tax")).await.unwrap();
        assert_eq!(next["do_on"], "2100-04-15");
        let mut spaces = next["spaces"].as_array().unwrap().clone();
        spaces.sort_by_key(|s| s.to_string());
        assert_eq!(next["space_id"], "money");
        assert_eq!(json!(spaces), json!(["home", "money"]));
    }

    #[tokio::test]
    async fn one_ticked_on_two_devices_comes_back_once() {
        for [first, then] in [["mac", "ipad"], ["ipad", "mac"]] {
            let app = TestApp::new().await;
            trash(&app).await;
            // The iPad ticked it first, whichever comes online first.
            for device in [first, then] {
                let ago = if device == "ipad" { 5_000 } else { 2_000 };
                push(
                    &app,
                    device,
                    &[("task", "trash", "status", json!("done"), ago)],
                )
                .await;
            }
            assert_eq!(
                turns(&app).await,
                ["2099-12-22 done archived", "2099-12-29 todo"]
            );
        }
    }

    #[tokio::test]
    async fn a_tick_taken_back_takes_the_next_one_along() {
        let app = TestApp::new().await;
        trash(&app).await;
        let status = |to: &str, ago| [("task", "trash", "status", json!(to), ago)];
        push(&app, "mac", &status("done", 9_000)).await;
        push(&app, "mac", &status("todo", 8_000)).await;
        assert_eq!(turns(&app).await, ["2099-12-22 todo"]);
        // A tick from before that comes late changes nothing.
        push(&app, "ipad", &status("done", 8_500)).await;
        assert_eq!(turns(&app).await, ["2099-12-22 todo"]);
        // Finished again, it comes back with what it has by then.
        let item = |field, value| ("checkitem", "bin", field, value, 7_500);
        push(
            &app,
            "mac",
            &[item("task_id", json!("trash")), item("text", json!("Bin"))],
        )
        .await;
        push(&app, "mac", &status("done", 7_000)).await;
        assert_eq!(
            turns(&app).await,
            ["2099-12-22 done archived", "2099-12-29 todo"]
        );
        push(&app, "mac", &status("todo", 6_000)).await;
        push(
            &app,
            "mac",
            &[("checkitem", "bin", "deleted", json!(true), 5_000)],
        )
        .await;
        push(&app, "mac", &status("done", 4_000)).await;
        let next = task(&app, &next_id("trash")).await.unwrap();
        assert_eq!(next["checklist"]["total"], 0, "{next}");
        // Both in one push, as from a device that was offline.
        let [a, b] = [status("todo", 3_000), status("done", 2_000)];
        push(&app, "mac", &[a[0].clone(), b[0].clone()]).await;
        assert_eq!(
            turns(&app).await,
            ["2099-12-22 done archived", "2099-12-29 todo"]
        );
    }

    #[tokio::test]
    async fn a_next_one_he_worked_on_stays_and_the_old_one_is_a_one_off() {
        for (field, value, last) in [
            ("priority", json!(1), "2099-12-29 todo"),
            ("status", json!("done"), "2099-12-29 done archived"),
        ] {
            let app = TestApp::new().await;
            trash(&app).await;
            push(
                &app,
                "mac",
                &[("task", "trash", "status", json!("done"), 9_000)],
            )
            .await;
            let next = next_id("trash");
            push(&app, "mac", &[("task", &next, field, value, 8_000)]).await;
            push(
                &app,
                "mac",
                &[("task", "trash", "status", json!("todo"), 7_000)],
            )
            .await;
            let all = turns(&app).await;
            assert_eq!(all[..2], ["2099-12-22 todo once", last]);
            // Finishing it now makes nothing.
            push(
                &app,
                "mac",
                &[("task", "trash", "status", json!("done"), 6_000)],
            )
            .await;
            assert_eq!(turns(&app).await.len(), all.len());
        }
    }

    #[tokio::test]
    async fn only_finishing_one_makes_the_next() {
        for (field, value) in [
            ("status", json!("canceled")),
            ("status", Value::Null),
            ("deleted", json!(true)),
            ("archived_at", json!(1_800_000_000_000i64)),
            ("repeats", Value::Null),
        ] {
            let app = TestApp::new().await;
            trash(&app).await;
            push(
                &app,
                "mac",
                &[("task", "trash", field, value.clone(), 9_000)],
            )
            .await;
            assert!(turns(&app).await.len() < 2, "{field} {value}");
            if field != "status" {
                push(
                    &app,
                    "mac",
                    &[("task", "trash", "status", json!("done"), 8_000)],
                )
                .await;
                assert!(turns(&app).await.len() < 2, "{field} {value}");
            }
        }
    }

    async fn move_on(app: &TestApp, today: &str) -> usize {
        let today = parse_date(today).unwrap();
        app.engine
            .write(Author::server(), move |w| move_missed(w, today))
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn a_missed_turn_moves_to_the_next_date() {
        let app = TestApp::new().await;
        trash(&app).await;
        let set = |field, value| ("task", "trash", field, value, 30_000);
        let item = |field, value| ("checkitem", "bin", field, value, 30_000);
        push(
            &app,
            "mac",
            &[
                set("do_until", json!("2099-12-23")),
                set("due", json!("2099-12-24")),
                set("status", json!("in_progress")),
                item("task_id", json!("trash")),
                item("text", json!("Bin")),
                item("done", json!(true)),
            ],
        )
        .await;
        assert_eq!(move_on(&app, "2099-12-28").await, 0);
        assert_eq!(move_on(&app, "2099-12-29").await, 1);
        assert_eq!(move_on(&app, "2099-12-29").await, 0);
        let t = task(&app, "trash").await.unwrap();
        for (field, value) in [
            ("do_on", "2099-12-29"),
            ("do_until", "2099-12-30"),
            ("due", "2099-12-31"),
            ("repeat_day", "2099-12-29"),
            ("missed_on", "2099-12-22"),
            ("next_on", "2100-01-05"),
            ("status", "todo"),
        ] {
            assert_eq!(t[field], value, "{field}");
        }
        assert_eq!(t["checklist"], json!({"total": 1, "done": 0}));
        // The server was off for weeks: it's this week's now.
        assert_eq!(move_on(&app, "2100-01-20").await, 1);
        let t = task(&app, "trash").await.unwrap();
        assert_eq!(t["do_on"], "2100-01-19");
        assert_eq!(t["missed_on"], "2100-01-12");
    }

    #[tokio::test]
    async fn only_an_open_task_in_the_lists_moves_on() {
        for (field, value) in [
            ("status", json!("canceled")),
            ("status", Value::Null),
            ("deleted", json!(true)),
            ("archived_at", json!(1_800_000_000_000i64)),
            ("repeats", Value::Null),
            // He moved this turn to a later day himself.
            ("do_on", json!("2099-12-31")),
        ] {
            let app = TestApp::new().await;
            trash(&app).await;
            push(
                &app,
                "mac",
                &[("task", "trash", field, value.clone(), 9_000)],
            )
            .await;
            assert_eq!(move_on(&app, "2099-12-30").await, 0, "{field} {value}");
        }
    }

    #[tokio::test]
    async fn a_tick_that_comes_after_the_move_finishes_the_turn_it_was_for() {
        const DAY: u64 = 24 * 60 * 60 * 1000;
        let app = TestApp::new().await;
        let today = habit_day(jiff::Timestamp::now(), server_zone());
        let on = |n: i64| add(today, n).to_string();
        // Every week on today's weekday, begun last week and never seen again.
        let rule = json!({"every": "week", "days": [today.weekday().to_monday_one_offset()]});
        let set = |field, value| ("task", "trash", field, value, 8 * DAY);
        push(
            &app,
            "mac",
            &[
                set("title", json!("Trash")),
                set("do_on", json!(on(-7))),
                set("repeat_day", json!(on(-7))),
                set("repeats", rule),
                set("status", json!("in_progress")),
            ],
        )
        .await;
        assert_eq!(move_on(&app, &on(0)).await, 1);
        // The phone ticked it three days ago, and only gets online now.
        push(
            &app,
            "phone",
            &[("task", "trash", "status", json!("done"), 3 * DAY)],
        )
        .await;
        assert_eq!(
            turns(&app).await,
            [
                format!("{} done archived", on(-7)),
                format!("{} todo", on(0))
            ]
        );
        let next = task(&app, &next_id("trash")).await.unwrap();
        assert_eq!(next["missed_on"], Value::Null);
    }

    #[tokio::test]
    async fn skipping_leaves_a_turn_out() {
        let app = TestApp::new().await;
        trash(&app).await;
        move_on(&app, "2099-12-29").await;
        let t = patch(&app, "trash", json!({"skip": true, "priority": 1})).await;
        assert_eq!(days(&t), ["2100-01-05", "2100-01-05", "2100-01-12"]);
        assert_eq!((&t["missed_on"], &t["priority"]), (&Value::Null, &json!(1)));
        patch(&app, "trash", json!({"skip": false})).await;
        for (body, before) in [
            (json!({"skip": 1}), json!({})),
            (json!({"skip": true}), json!({"repeats": null})),
        ] {
            patch(&app, "trash", before).await;
            let uri = "/api/v2/tasks/trash";
            let (status, _) = app.request(Method::PATCH, uri, Some(body)).await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
        }
    }

    #[test]
    fn looks_every_hour_and_when_the_day_ends() {
        let zone = server_zone();
        let at = |h: i8, m: i8| {
            let t = jiff::civil::date(2026, 12, 24).at(h, m, 0, 0);
            zone.to_timestamp(t).unwrap()
        };
        assert_eq!(wait(at(12, 0)).as_secs(), 3600);
        assert_eq!(wait(at(3, 50)).as_secs(), 601);
    }
}
