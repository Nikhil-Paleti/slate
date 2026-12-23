//! Tools that change slate. Every write goes through the same paths as the
//! REST API, so the same rules apply, and is recorded with the agent as its
//! author, so the web app marks it and can undo it.

use serde_json::{Map, Value, json};

use super::names::{Names, priority_number};
use super::tools::{Ctx, ToolError, ToolResult};
use crate::engine::LocalWriter;
use crate::model::Entity;
use crate::rest::{self, Fields};

const STATUS: &str = "backlog, todo, in_progress, done or canceled";

fn task_fields() -> Map<String, Value> {
    let props = json!({
        "title": { "type": "string", "description": "Short and specific, like a commit subject." },
        "kind": { "type": "string", "enum": ["task", "note"], "description": "task (default): work to do. note: something to keep, like a course, a link or an idea: a task with no status. It takes no time or subtasks, and task lists skip it. Send note to make a task a note, and task to make a note a task." },
        "description": { "type": "string", "description": "Markdown." },
        "status": { "type": "string", "enum": ["backlog", "todo", "in_progress", "done", "canceled", "none"], "description": "none is a note." },
        "priority": { "type": "string", "description": "urgent, high, medium, low or none; u, h, m, l or 1-4 also work." },
        "labels": { "type": "array", "items": { "type": "string" }, "description": "Label names. Each must exist." },
        "new_labels": { "type": "array", "items": { "type": "string" }, "description": "Label names to put on the task, made if they don't exist yet. Use only for labels you mean to add; a typo makes a new label." },
        "due": { "type": ["string", "null"], "description": "YYYY-MM-DD, or null for no due date." },
        "estimate": { "type": ["string", "integer", "null"], "description": "How long it should take: minutes (90) or text like 45m, 2h, 1h30. A task needs one. null clears it." },
        "estimate_minutes": { "type": ["integer", "null"], "description": "The same as estimate, named as tasks show it: whole minutes. Give one of the two." },
        "do_on": { "type": ["string", "null"], "description": "YYYY-MM-DD: the day to work on it, apart from when it's due. A task needs one. null clears it." },
        "do_at": { "type": ["string", "null"], "description": "24-hour HH:MM: the time to work on it on its do_on day; its estimate is how long. Needs a do_on: send one with it unless the task has one. Clearing do_on clears it too. null clears it." },
        "topic": { "type": ["string", "null"], "description": "Topic name or id, or null for none." },
        "parent": { "type": ["string", "null"], "description": "Short id of the parent task (one level deep), or null." },
        "spaces": super::spaces::spaces_schema("the spaces to put this task or note in, replacing the ones it was put in before. null or [] for none. In a topic it's in the topic's spaces already, so name only others.")
    });
    props.as_object().cloned().unwrap_or_default()
}

pub fn create_task_schema() -> Value {
    let mut props = task_fields();
    props.insert(
        "allow_duplicate".into(),
        json!({ "type": "boolean", "description": "Make it even if an open task has nearly the same title. Default false." }),
    );
    props.insert(
        "checklist".into(),
        json!({ "type": "array", "items": { "type": "string" }, "description": "Checklist items to start with, in order." }),
    );
    props.insert(
        "near".into(),
        json!({ "type": "string", "description": "Short id of a card on a canvas: the new task or note goes on that canvas beside it (and in its frame). Its own topic's or space's canvas comes first if that card is there. Either way, a task in a topic or space also goes on that one's canvas, a subtask under its parent." }),
    );
    props.insert(
        "link".into(),
        json!({ "type": "string", "enum": crate::model::LINK_KINDS, "description": "With near: also links near to the new one. source: near led to it, like a paper's note and the task it gave. relates: they relate. blocks: near blocks it." }),
    );
    json!({ "type": "object", "properties": props, "required": ["title"],
            "additionalProperties": false })
}

pub fn update_task_schema() -> Value {
    let mut props = task_fields();
    props.insert(
        "id".into(),
        json!({ "type": "string", "description": "Short id, e.g. 7k3m9x2q." }),
    );
    props.insert("archived".into(), json!({ "type": "boolean", "description": "true archives it: it leaves lists, the board and get_context but stays editable, searchable and counted, and its subtasks go with it. false brings it back. Setting an archived task back to an open status brings it back too." }));
    props.insert("add_labels".into(), json!({ "type": "array", "items": { "type": "string" }, "description": "Label names to add, keeping the others." }));
    props.insert("remove_labels".into(), json!({ "type": "array", "items": { "type": "string" }, "description": "Label names to take off." }));
    props.insert("add_spaces".into(), json!({ "type": "array", "items": { "type": "string" }, "description": "Space names to put it in as well, keeping the others." }));
    props.insert("remove_spaces".into(), json!({ "type": "array", "items": { "type": "string" }, "description": "Space names to take it out of. One it's in through its topic stays: change the topic's spaces for that." }));
    if let Value::Object(more) = super::checklist::task_edit_props() {
        props.extend(more);
    }
    props.extend(super::order::props());
    json!({ "type": "object", "properties": props, "required": ["id"],
            "additionalProperties": false })
}

fn names_list(v: &Value, what: &str) -> Result<Vec<String>, ToolError> {
    match v {
        Value::Null => Ok(vec![]),
        Value::Array(a) => a
            .iter()
            .map(|x| x.as_str().map(str::to_owned))
            .collect::<Option<_>>()
            .ok_or_else(|| ToolError(format!("{what} must be a list of names"))),
        _ => Err(ToolError(format!("{what} must be a list of names"))),
    }
}

/// Turns an agent's arguments into task fields. `current_labels` are the
/// task's label ids, for add/remove.
fn fields(
    c: &rusqlite::Connection,
    names: &Names,
    args: &Value,
    current_labels: Vec<String>,
) -> Result<Fields, ToolError> {
    let mut f = Fields::new();
    for key in ["title", "description"] {
        match &args[key] {
            Value::Null => {}
            Value::String(s) => {
                f.insert(key.into(), json!(s.trim()));
            }
            _ => return Err(ToolError(format!("{key} must be text"))),
        }
    }
    let status = args["status"].as_str();
    match (
        args.get("kind").map(|k| k.as_str().unwrap_or_default()),
        status,
    ) {
        (None, _) | (Some("task"), None) => {}
        (Some("note"), None | Some("none")) => {
            f.insert("status".into(), Value::Null);
        }
        (Some("task"), Some(s)) if s != "none" => {}
        (Some("task" | "note"), Some(_)) => {
            return Err(ToolError(
                "a note is a task with no status: send kind or status, not both".into(),
            ));
        }
        _ => return Err(ToolError("kind must be task or note".into())),
    }
    if let Some(a) = args.get("archived") {
        let at = match a.as_bool() {
            Some(true) => json!(crate::timer::now_ms()),
            Some(false) => Value::Null,
            None => return Err(ToolError("archived must be true or false".into())),
        };
        f.insert("archived_at".into(), at);
    }
    if let Some(s) = args.get("status") {
        match s.as_str() {
            Some("none") => f.insert("status".into(), Value::Null),
            Some(s) => f.insert("status".into(), json!(s)),
            None => return Err(ToolError(format!("status must be {STATUS}"))),
        };
    }
    if let Some(p) = args.get("priority") {
        let p = p
            .as_str()
            .ok_or_else(|| ToolError("priority must be text".into()))?;
        f.insert("priority".into(), json!(priority_number(p)?));
    }
    if let Some(due) = args.get("due") {
        f.insert("due".into(), due.clone());
    }
    if let Some(day) = args.get("do_on") {
        f.insert("do_on".into(), day.clone());
    }
    if let Some(at) = args.get("do_at") {
        f.insert("do_at".into(), at.clone());
    }
    let estimate = match (args.get("estimate"), args.get("estimate_minutes")) {
        (Some(_), Some(_)) => {
            return Err(ToolError(
                "give estimate or estimate_minutes, not both".into(),
            ));
        }
        (est, minutes) => est.or(minutes),
    };
    if let Some(est) = estimate {
        let minutes = match est {
            Value::Null => Value::Null,
            v => json!(
                crate::duration::from_json(v).map_err(|e| ToolError(format!("estimate: {e}")))?
            ),
        };
        f.insert("estimate".into(), minutes);
    }
    if let Some(topic) = args.get("topic") {
        let id = match topic.as_str() {
            None => Value::Null,
            Some(p) => json!(names.topic(p)?.id),
        };
        f.insert("topic_id".into(), id);
    }
    if let Some(parent) = args.get("parent") {
        let id = match parent.as_str() {
            None => Value::Null,
            Some(p) => names
                .find_task(c, p)
                .map_err(|e| ToolError(e.to_string()))?
                .map(|i| i["id"].clone())
                .ok_or_else(|| ToolError(format!("no parent task {p:?}")))?,
        };
        f.insert("parent_id".into(), id);
    }
    if let Some(spaces) = args.get("spaces") {
        let ids = super::spaces::space_ids(names, spaces, "spaces")?;
        f.insert("spaces".into(), json!(ids));
    }
    let label_id = |n: &String| names.label(n).map(|l| l.id.clone());
    let set = names_list(&args["labels"], "labels")?;
    let add = names_list(&args["add_labels"], "add_labels")?;
    let remove = names_list(&args["remove_labels"], "remove_labels")?;
    if args.get("labels").is_some() || !add.is_empty() || !remove.is_empty() {
        let mut labels = if args.get("labels").is_some() {
            set.iter().map(label_id).collect::<Result<Vec<_>, _>>()?
        } else {
            current_labels
        };
        for id in add.iter().map(label_id) {
            let id = id?;
            if !labels.contains(&id) {
                labels.push(id);
            }
        }
        for id in remove.iter().map(label_id) {
            let id = id?;
            labels.retain(|l| *l != id);
        }
        f.insert("labels".into(), json!(labels));
    }
    Ok(f)
}

/// Ids of the `new_labels` for a task: the label of that name, or a new one.
fn new_labels(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<Vec<String>, ToolError> {
    let mut ids = Vec::new();
    for name in names_list(&args["new_labels"], "new_labels")? {
        let name = name.trim().trim_start_matches('#').trim();
        if name.is_empty() {
            return Err(ToolError("new_labels can't hold an empty name".into()));
        }
        let id = match names.label_named(name) {
            Some(l) => l.id.clone(),
            None => match ids
                .iter()
                .position(|(n, _): &(String, String)| n.eq_ignore_ascii_case(name))
            {
                Some(i) => ids[i].1.clone(),
                None => {
                    let mut f = Fields::new();
                    f.insert("name".into(), json!(name));
                    f.insert("color".into(), json!(crate::defaults::label_color(name)));
                    f.insert("id".into(), json!(w.new_id()));
                    let (id, fields) = rest::prepare(f, &[("deleted", json!(false))], &["name"])?;
                    rest::insert_in(w, Entity::Label, &id, fields)?;
                    id
                }
            },
        };
        ids.push((name.to_owned(), id));
    }
    Ok(ids.into_iter().map(|(_, id)| id).collect())
}

/// Puts label ids on fields that may already set labels, else on `current`.
fn add_label_ids(f: &mut Fields, current: Vec<String>, add: Vec<String>) {
    if add.is_empty() {
        return;
    }
    let mut labels: Vec<String> = match f.get("labels").and_then(Value::as_array) {
        Some(set) => set
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
        None => current,
    };
    for id in add {
        if !labels.contains(&id) {
            labels.push(id);
        }
    }
    f.insert("labels".into(), json!(labels));
}

/// Little words a title can gain or lose and still mean the same.
const FILLER: &[&str] = &["a", "an", "the", "to", "for", "of", "my", "on", "in"];

/// A title made plain for comparing: lower case, words only, no filler.
fn plain(title: &str) -> String {
    title
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !FILLER.contains(w))
        .collect::<Vec<_>>()
        .join(" ")
}

/// An open task (or a note, with `note`) the caller may see whose title is
/// nearly `title`: the same words give or take filler, or a letter or two off in a
/// longer title. Its short id and title.
pub fn near_duplicate(
    c: &rusqlite::Connection,
    names: &Names,
    title: &str,
    note: bool,
) -> rusqlite::Result<Option<(String, String)>> {
    let want = plain(title);
    if want.is_empty() {
        return Ok(None);
    }
    // A letter off per 12, so short titles must match exactly.
    let allowed = want.chars().count() / 12;
    let mut stmt = c.prepare_cached(&format!(
        "SELECT t.short_id, t.title FROM tasks t
         WHERE t.deleted = 0 AND (?2 IS NULL OR {})
           AND CASE WHEN ?1 THEN t.status IS NULL AND t.archived_at IS NULL
                    ELSE t.status IN ('backlog', 'todo', 'in_progress') END",
        crate::space_items::task_in_any("t", "?2")
    ))?;
    let only = names.only().map(|o| json!(o).to_string());
    let rows = stmt.query_map(rusqlite::params![note, only], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (id, other) = row?;
        let have = plain(&other);
        if have == want || super::names::distance(&have, &want) <= allowed {
            return Ok(Some((id, other)));
        }
    }
    Ok(None)
}

/// Reads a task back in full, as `get_task` shows it.
pub async fn show(ctx: &Ctx<'_>, id: String) -> ToolResult {
    let only = ctx.spaces.clone();
    ctx.engine
        .db
        .call(move |c| {
            let names = Names::load(c, only.as_deref())?;
            Ok(super::read::task_view(c, &names, &id)?
                .ok_or_else(|| ToolError("the task is gone".into())))
        })
        .await?
}

/// Fields a new task starts with when the agent leaves them out.
fn task_defaults() -> [(&'static str, Value); 11] {
    [
        ("description", json!("")),
        ("priority", json!(0)),
        ("labels", json!([])),
        ("due", Value::Null),
        ("estimate", Value::Null),
        ("do_on", Value::Null),
        ("do_at", Value::Null),
        ("topic_id", Value::Null),
        ("parent_id", Value::Null),
        ("position", json!("")),
        ("deleted", json!(false)),
    ]
}

/// Creates a task inside an open write and returns its id, with the names of
/// the closed topic or space it opened again. Names resolve against `names`,
/// which also holds the caller's space limit.
pub fn create_task_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<(String, Vec<String>), ToolError> {
    if args["title"].as_str().is_none_or(|t| t.trim().is_empty()) {
        return Err(ToolError("title is required".into()));
    }
    if args["allow_duplicate"] != true
        && let Some((id, title)) = near_duplicate(
            w.tx(),
            names,
            args["title"].as_str().unwrap_or_default(),
            args["kind"] == "note" || args["status"] == "none",
        )?
    {
        return Err(ToolError(format!(
            "{id} {title:?} is already open; change it with update_task, or \
             pass allow_duplicate: true to make another"
        )));
    }
    let checklist = match &args["checklist"] {
        Value::Null => vec![],
        Value::Array(a) if a.is_empty() => vec![],
        v => super::checklist::texts(v, "checklist")?,
    };
    let mut f = fields(w.tx(), names, args, vec![])?;
    super::files::check_shown(w, names, f.get("description"), &Value::Null)?;
    let made = new_labels(w, names, args)?;
    add_label_ids(&mut f, vec![], made);
    // An agent limited to some spaces works in the first of them unless it
    // says where.
    let placed = |field: &str| {
        f.get(field)
            .is_some_and(|v| !v.is_null() && *v != json!([]))
    };
    if let Some(home) = names.home()
        && !placed("spaces")
        && !placed("topic_id")
    {
        f.insert("spaces".into(), json!([home.id]));
    }
    f.insert("id".into(), json!(w.new_id()));
    if !f.contains_key("status") {
        let status = rest::default_task_status(&f);
        f.insert("status".into(), status);
    }
    let (id, fields) = rest::prepare(f, &task_defaults(), &["title"])?;
    rest::insert_in(w, Entity::Task, &id, fields)?;
    super::checklist::add_in(w, &id, checklist)?;
    match (&args["near"], &args["link"]) {
        (Value::Null, Value::Null) => {}
        (Value::Null, _) => return Err(ToolError("link needs near: the card to link from".into())),
        (near, link) => super::canvas::place_new_near(w, names, &id, near, link)?,
    }
    // Everything homed on a topic or space sits on its canvas.
    crate::canvas::place_at_home_in(w, &id)?;
    let reopened = crate::closing::reopen_home_in(w, &id)?;
    stays_in(w, names, &id, None)?;
    Ok((id, reopened))
}

/// Keeps an agent limited to some spaces from putting a task out of them,
/// where it would lose sight of it, or into a topic or space it can't see.
/// `was` is the task before, unless it's new.
pub(super) fn stays_in(
    w: &LocalWriter<'_>,
    names: &Names,
    id: &str,
    was: Option<&Value>,
) -> Result<(), ToolError> {
    if !names.limited {
        return Ok(());
    }
    let Some(task) = names.find_task(w.tx(), id)? else {
        return Err(ToolError(format!(
            "you may only work in {}: keep the task in one of them",
            match names.spaces.as_slice() {
                [] => "no space".to_owned(),
                some => some
                    .iter()
                    .map(|a| a.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
            }
        )));
    };
    // Out of a topic, a task keeps the topic's main space: not a new one.
    let had = |field: &str, id: &str| {
        was.is_some_and(|t| {
            t[field] == id
                || t["spaces"]
                    .as_array()
                    .is_some_and(|s| s.contains(&json!(id)))
        })
    };
    let new = |field: &str| task[field].as_str().filter(|id| !had(field, id));
    if new("topic_id").is_some_and(|t| names.topic_name(t).is_none()) {
        return Err(ToolError(
            "that would put it in a topic you can't see (a subtask goes in its parent's): \
             give a topic of yours with topic"
                .into(),
        ));
    }
    if new("space_id").is_some_and(|s| names.space_name(s).is_none()) {
        return Err(ToolError(
            "that would put it in a space you can't see".into(),
        ));
    }
    Ok(())
}

/// Changes a task inside an open write and returns its id.
pub fn update_task_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<String, ToolError> {
    let Some(given) = args["id"].as_str() else {
        return Err(ToolError("id is required, e.g. 7k3m9x2q".into()));
    };
    let Some(task) = names.find_task(w.tx(), given)? else {
        return Err(ToolError(format!("no task {given:?}")));
    };
    let labels: Vec<String> = task["labels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|l| l.as_str().map(str::to_owned))
        .collect();
    let mut f = fields(w.tx(), names, args, labels.clone())?;
    super::files::check_shown(w, names, f.get("description"), &task["description"])?;
    let made = new_labels(w, names, args)?;
    add_label_ids(&mut f, labels, made);
    if names.limited && f.contains_key("spaces") {
        let own = crate::space_items::own(w.tx(), task["id"].as_str().unwrap_or_default())?;
        super::spaces::keep_unseen(names, &own, &mut f);
    }
    super::spaces::add_and_remove(names, args, &task["spaces"], &mut f)?;
    // Said to be a task, a note starts like a new one.
    if args["kind"] == "task" && task["status"].is_null() && !f.contains_key("status") {
        let mut plan = Fields::new();
        let estimate = f.get("estimate").unwrap_or(&task["estimate"]);
        plan.insert("estimate".into(), estimate.clone());
        f.insert("status".into(), rest::default_task_status(&plan));
    }
    let id = task["id"].as_str().unwrap_or_default().to_owned();
    let checklist = super::checklist::task_edits_in(w, &id, args)?;
    if f.is_empty() && !checklist && !super::order::asked(args) {
        return Err(ToolError("nothing to change".into()));
    }
    if !f.is_empty() {
        crate::closing::update_task_in(w, &id, f)?;
        stays_in(w, names, &id, Some(&task))?;
    }
    super::order::place_in(w, names, &id, args)?;
    Ok(id)
}

/// Runs `step` in one write with the names the caller may use, so a step
/// that fails leaves nothing behind.
pub async fn in_write<T, F>(ctx: &Ctx<'_>, step: F) -> Result<T, ToolError>
where
    F: FnOnce(&mut LocalWriter<'_>, &Names) -> Result<T, ToolError> + Send + 'static,
    T: Send + 'static,
{
    let only = ctx.spaces.clone();
    Ok(ctx
        .engine
        .write(ctx.author(), move |w| {
            let names = Names::load(w.tx(), only.as_deref())?;
            w.keep_to(names.only());
            step(w, &names).map_err(anyhow::Error::new)
        })
        .await?)
}

/// `create_task`.
pub async fn create_task(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let (id, reopened) = in_write(ctx, move |w, names| create_task_in(w, names, &args)).await?;
    let mut task = show(ctx, id).await?;
    if !reopened.is_empty() {
        task["reopened"] = json!(reopened);
    }
    Ok(task)
}

/// `update_task`.
pub async fn update_task(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let id = in_write(ctx, move |w, names| update_task_in(w, names, &args)).await?;
    show(ctx, id).await
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{seed, tool, tool_error};
    use crate::testutil::TestApp;
    use axum::http::{Method, StatusCode};
    use serde_json::{Value, json};

    #[tokio::test]
    async fn create_with_names() {
        let app = TestApp::new().await;
        seed(&app).await;
        let new = tool(
            &app,
            "create_task",
            json!({"title": "  Ship the beta ", "priority": "high",
                   "labels": ["bug"], "topic": "launch", "due": "2026-12-24",
                   "parent": "00000001"}),
        )
        .await;
        assert_eq!(new["id"], "00000004");
        assert_eq!(new["title"], "Ship the beta");
        assert_eq!(new["status"], "backlog", "no estimate, so Backlog");
        assert_eq!(new["priority"], "high");
        assert_eq!(new["labels"], json!(["bug"]));
        assert_eq!(new["topic"], "Launch");
        assert_eq!(new["due"], "2026-12-24");
        assert_eq!(new["parent"], "00000001");

        let plain = tool(&app, "create_task", json!({"title": "Call mom"})).await;
        assert_eq!(plain["id"], "00000005");
        assert!(plain.get("labels").is_none());
    }

    #[tokio::test]
    async fn a_subtask_goes_in_its_parents_topic() {
        let app = TestApp::new().await;
        seed(&app).await;
        let kid = tool(
            &app,
            "create_task",
            json!({"title": "Repro the bug", "parent": "00000001"}),
        )
        .await;
        assert_eq!(kid["topic"], "Launch", "{kid}");
        let loose = tool(&app, "create_task", json!({"title": "Read the logs"})).await;
        assert!(loose.get("topic").is_none(), "{loose}");
        let moved = tool(
            &app,
            "update_task",
            json!({"id": loose["id"], "parent": "00000001"}),
        )
        .await;
        assert_eq!(moved["topic"], "Launch", "{moved}");
    }

    #[tokio::test]
    async fn create_with_checklist_and_new_labels() {
        let app = TestApp::new().await;
        seed(&app).await;
        let new = tool(
            &app,
            "create_task",
            json!({"title": "Set up CI", "labels": ["bug"],
                   "new_labels": ["infra", "Bug", "#infra"],
                   "checklist": ["Pick a runner", "Cache deps"]}),
        )
        .await;
        assert_eq!(
            new["labels"],
            json!(["bug", "infra"]),
            "bug reused, infra made once"
        );
        assert_eq!(
            new["checklist"][1],
            json!({"n": 2, "text": "Cache deps", "done": false})
        );
        let task = tool(&app, "get_task", json!({"id": new["id"]})).await;
        assert_eq!(task, new, "a write answers with the task in full");
        let ctx = tool(&app, "get_context", json!({})).await;
        assert_eq!(ctx["labels"], json!(["bug", "errand", "infra"]));

        // A new label on an update.
        let moved = tool(
            &app,
            "update_task",
            json!({"id": "00000003", "new_labels": ["home"]}),
        )
        .await;
        assert_eq!(moved["labels"], json!(["errand", "home"]));

        // One bad part and nothing is made, not even the label.
        let msg = tool_error(
            &app,
            "create_task",
            json!({"title": "x", "new_labels": ["later"], "checklist": [" "]}),
        )
        .await;
        assert!(msg.contains("checklist"), "{msg}");
        let ctx = tool(&app, "get_context", json!({})).await;
        assert_eq!(ctx["labels"], json!(["bug", "errand", "home", "infra"]));
    }

    #[tokio::test]
    async fn notes_through_the_task_tools() {
        let app = TestApp::new().await;
        seed(&app).await;
        // A note can be in no topic and no space.
        let note = json!({"title": "Rust book", "status": "none"});
        let note = tool(&app, "create_task", note).await;
        assert_eq!(note["kind"], "note");
        let msg = json!({"title": "x", "kind": "note", "status": "todo"});
        let msg = tool_error(&app, "create_task", msg).await;
        assert!(msg.contains("not both"), "{msg}");
        // A note may share a task's title.
        let note = tool(
            &app,
            "create_task",
            json!({"title": "Fix login bug", "kind": "note", "topic": "Launch"}),
        )
        .await;
        assert!(note.get("status").is_none(), "{note}");
        let id = note["id"].as_str().unwrap().to_owned();
        let open = tool(&app, "list_tasks", json!({"space": "Work"})).await;
        assert!(!open.to_string().contains(&id), "{open}");
        let notes = tool(&app, "list_tasks", json!({"kind": "note"})).await;
        assert_eq!(notes["tasks"].as_array().unwrap().len(), 2, "{notes}");
        let ctx = tool(&app, "get_context", json!({})).await;
        assert_eq!(ctx["open_notes"], 2, "{ctx}");
        // Flipped back to a task, it shows in lists again.
        let msg = tool_error(&app, "update_task", json!({"id": id, "kind": "task"})).await;
        assert!(msg.contains("needs an estimate and a day"), "{msg}");
        let plan = json!({"id": id, "kind": "task", "estimate": "2h", "do_on": "2026-12-28"});
        let task = tool(&app, "update_task", plan).await;
        assert!(task.get("kind").is_none(), "{task}");
        assert_eq!(task["status"], "todo");
        let msg = tool_error(&app, "update_task", json!({"id": id, "kind": "idea"})).await;
        assert!(msg.contains("task or note"), "{msg}");
        // A task becomes a note, and keeps its estimate for when it's back.
        let task = tool(
            &app,
            "create_task",
            json!({"title": "Watch the course", "topic": "Launch", "estimate": 30, "do_on": "2026-12-28"}),
        )
        .await;
        assert_eq!(task["status"], "todo");
        let note = tool(
            &app,
            "update_task",
            json!({"id": task["id"], "kind": "note"}),
        )
        .await;
        assert_eq!((&note["kind"], note.get("status")), (&json!("note"), None));
        let back = json!({"id": task["id"], "kind": "task"});
        let back = tool(&app, "update_task", back).await;
        assert_eq!(
            (&back["status"], &back["estimate_minutes"]),
            (&json!("todo"), &json!(30))
        );
    }

    #[tokio::test]
    async fn a_new_task_needs_a_plan_or_is_a_note() {
        let app = TestApp::new().await;
        seed(&app).await;
        for (args, want) in [
            (
                json!({"title": "Plan it", "estimate": null}),
                "an estimate and a day",
            ),
            (
                json!({"title": "Plan it", "estimate": "1h"}),
                "a day: send do_on",
            ),
            (
                json!({"title": "Plan it", "do_on": "2026-12-28"}),
                "an estimate",
            ),
        ] {
            let msg = tool_error(&app, "create_task", args).await;
            assert!(msg.contains(want), "{msg}");
            assert!(
                msg.contains("Ask the owner") && msg.contains("status none"),
                "{msg}"
            );
        }
        let found = tool(&app, "list_tasks", json!({"query": "plan", "kind": "all"})).await;
        assert_eq!(
            found["tasks"],
            json!([]),
            "a refused one isn't kept as a note"
        );
        let args = json!({"title": "Plan it", "estimate": "1h", "do_on": "2026-12-28"});
        let task = tool(&app, "create_task", args).await;
        assert_eq!(
            (&task["status"], &task["do_on"]),
            (&json!("todo"), &json!("2026-12-28"))
        );
        // A subtask is part of its parent's plan.
        let part = json!({"title": "First half", "parent": task["id"], "status": "todo"});
        assert_eq!(tool(&app, "create_task", part).await["status"], "todo");
        // One from before keeps its status until it moves on.
        let edit = json!({"id": "00000001", "title": "Fix the login"});
        tool(&app, "update_task", edit).await;
        let start = json!({"id": "00000001", "status": "in_progress"});
        let msg = tool_error(&app, "update_task", start).await;
        assert!(
            msg.starts_with("00000001 needs an estimate and a day"),
            "{msg}"
        );
    }

    #[tokio::test]
    async fn create_refuses_a_near_duplicate() {
        let app = TestApp::new().await;
        seed(&app).await;
        for title in ["Fix login bug", "fix the login bug?", "Fix  login bugs"] {
            let msg = tool_error(&app, "create_task", json!({"title": title})).await;
            assert!(
                msg.starts_with("00000001 \"Fix login bug\" is already open"),
                "{title}: {msg}"
            );
        }
        // A done task or a different title is fine.
        tool(&app, "create_task", json!({"title": "Write launch post"})).await;
        tool(&app, "create_task", json!({"title": "Fix signup bug"})).await;
        let again = tool(
            &app,
            "create_task",
            json!({"title": "Fix login bug", "allow_duplicate": true}),
        )
        .await;
        assert_eq!(again["title"], "Fix login bug");
    }

    #[tokio::test]
    async fn update_edits_the_checklist_in_the_same_call() {
        let app = TestApp::new().await;
        seed(&app).await;
        tool(
            &app,
            "add_checklist_items",
            json!({"id": "00000003", "items": ["Milk", "Eggs", "Bread"]}),
        )
        .await;
        let out = tool(
            &app,
            "update_task",
            json!({"id": "00000003", "priority": "high",
                   "checklist_edits": [{"item": 1, "remove": true}, {"item": 2, "done": true},
                                       {"item": "bread", "text": "Rye bread"}],
                   "add_checklist": ["Coffee"]}),
        )
        .await;
        assert_eq!(out["priority"], "high");
        assert_eq!(out["description"], "", "the full task comes back");
        assert_eq!(
            out["checklist"],
            json!([{"n": 1, "text": "Eggs", "done": true},
                   {"n": 2, "text": "Rye bread", "done": false},
                   {"n": 3, "text": "Coffee", "done": false}])
        );

        // Checklist alone is a change; a bad edit leaves everything as it was.
        tool(
            &app,
            "update_task",
            json!({"id": "00000003", "add_checklist": ["Tea"]}),
        )
        .await;
        let msg = tool_error(
            &app,
            "update_task",
            json!({"id": "00000003", "title": "Shop", "checklist_edits": [{"item": 1, "done": false}, {"item": 9, "done": true}]}),
        )
        .await;
        assert!(msg.contains("9"), "{msg}");
        let task = tool(&app, "get_task", json!({"id": "00000003"})).await;
        assert_eq!(task["title"], "Buy groceries");
        assert_eq!(task["checklist"][0]["done"], true);
        assert_eq!(task["checklist"].as_array().unwrap().len(), 4);
    }

    #[tokio::test]
    async fn create_suggests_close_names() {
        let app = TestApp::new().await;
        seed(&app).await;
        let msg = tool_error(
            &app,
            "create_task",
            json!({"title": "x", "labels": ["bugs"]}),
        )
        .await;
        assert!(msg.contains("did you mean \"bug\""), "{msg}");
        let msg = tool_error(&app, "create_task", json!({"title": "x", "topic": "Lanch"})).await;
        assert!(msg.contains("did you mean \"Launch\""), "{msg}");
    }

    #[tokio::test]
    async fn create_explains_mistakes() {
        let app = TestApp::new().await;
        seed(&app).await;
        let bad = [
            (json!({"title": "x", "spaces": ["Home"]}), "no space"),
            (json!({"title": " "}), "title is required"),
            (json!({"title": "x", "labels": ["later"]}), "no label"),
            (json!({"title": "x", "topic": "Garden"}), "no topic"),
            (json!({"title": "x", "due": "tomorrow"}), "YYYY-MM-DD"),
            (json!({"title": "x", "status": "doing"}), "status must be"),
            (json!({"title": "x", "parent": "WRK-9"}), "no parent"),
        ];
        for (args, want) in bad {
            let msg = tool_error(&app, "create_task", args.clone()).await;
            assert!(msg.contains(want), "{args}: {msg}");
        }
        let (_, list) = app.get("/api/v2/tasks").await;
        assert_eq!(
            list["tasks"].as_array().unwrap().len(),
            3,
            "nothing was made"
        );
    }

    #[tokio::test]
    async fn estimates_and_do_on() {
        let app = TestApp::new().await;
        seed(&app).await;
        let out = tool(
            &app,
            "update_task",
            json!({"id": "00000001", "estimate": "1h30", "do_on": "2026-12-18", "do_at": "14:00"}),
        )
        .await;
        assert_eq!(out["estimate_minutes"], 90);
        assert_eq!(out["do_on"], "2026-12-18");
        assert_eq!(out["do_at"], "14:00");
        let out = tool(
            &app,
            "update_task",
            json!({"id": "00000001", "estimate": 45}),
        )
        .await;
        assert_eq!(out["estimate_minutes"], 45);
        let msg = tool_error(
            &app,
            "update_task",
            json!({"id": "00000001", "do_on": null, "do_at": "15:00"}),
        )
        .await;
        assert!(msg.contains("send do_on"), "{msg}");
        let no_day = json!({"id": "00000001", "do_on": null});
        let msg = tool_error(&app, "update_task", no_day).await;
        assert!(
            msg.contains("Ask the owner"),
            "open work keeps its plan: {msg}"
        );
        let out = tool(
            &app,
            "update_task",
            json!({"id": "00000001", "status": "none", "do_on": null}),
        )
        .await;
        assert!(
            out.get("do_at").is_none(),
            "a time goes with its day: {out}"
        );
        for (word, want) in [
            ("med", "medium"),
            ("l", "low"),
            ("4", "low"),
            ("no", "none"),
        ] {
            let out = tool(
                &app,
                "update_task",
                json!({"id": "00000001", "priority": word}),
            )
            .await;
            assert_eq!(
                out.get("priority")
                    .and_then(Value::as_str)
                    .unwrap_or("none"),
                want,
                "{word}"
            );
        }
        let out = tool(
            &app,
            "update_task",
            json!({"id": "00000001", "estimate_minutes": 50}),
        )
        .await;
        assert_eq!(out["estimate_minutes"], 50, "the name tasks show works too");
        let out = tool(
            &app,
            "update_task",
            json!({"id": "00000001", "estimate": null, "do_on": null, "do_at": null}),
        )
        .await;
        assert!(
            out.get("estimate_minutes").is_none()
                && out.get("do_on").is_none()
                && out.get("do_at").is_none(),
            "{out}"
        );
        for (est, want) in [
            (json!("soon"), "can't read"),
            (json!("1d"), "try 90m, 1h"),
            (json!(0), "at least 1"),
        ] {
            let msg = tool_error(
                &app,
                "update_task",
                json!({"id": "00000001", "estimate": est}),
            )
            .await;
            assert!(msg.contains(want), "{est}: {msg}");
        }
    }

    #[tokio::test]
    async fn update_changes_only_what_is_sent() {
        let app = TestApp::new().await;
        seed(&app).await;
        let out = tool(
            &app,
            "update_task",
            json!({"id": "00000001", "status": "in_progress", "estimate": "1h", "do_on": "2026-12-18", "add_labels": ["errand"]}),
        )
        .await;
        assert_eq!(out["status"], "in_progress");
        assert_eq!(out["labels"], json!(["bug", "errand"]));
        assert_eq!(out["topic"], "Launch", "untouched");

        let out = tool(
            &app,
            "update_task",
            json!({"id": "00000001", "remove_labels": ["bug"], "topic": null, "due": "2027-01-02"}),
        )
        .await;
        assert_eq!(out["labels"], json!(["errand"]));
        assert!(out.get("topic").is_none());
        assert_eq!(out["due"], "2027-01-02");

        let moved = json!({"id": "00000003", "spaces": ["Work"]});
        let moved = tool(&app, "update_task", moved).await;
        assert_eq!(moved["spaces"], json!(["Work"]));

        let msg = tool_error(&app, "update_task", json!({"id": "00000001"})).await;
        assert!(msg.contains("nothing to change"), "{msg}");
        let msg = tool_error(
            &app,
            "update_task",
            json!({"id": "00000001", "priority": "asap"}),
        )
        .await;
        assert!(msg.contains("priority"), "{msg}");
        let msg = tool_error(&app, "update_task", json!({"id": "WRK-77", "title": "x"})).await;
        assert!(msg.contains("no task"), "{msg}");
    }

    /// Calls a tool through the test proxy and returns the JSON-RPC result.
    async fn call_as(app: &TestApp, via: &str, scope: &str, name: &str, args: Value) -> Value {
        let headers = [
            ("x-auth-user", "Nikhil"),
            ("x-auth-via", via),
            ("x-auth-agent", "Claude"),
            ("x-auth-scope", scope),
        ];
        let (status, body) = app
            .request_with(
                Method::POST,
                "/mcp",
                Some(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                            "params": {"name": name, "arguments": args}})),
                &headers,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["result"].clone()
    }

    #[tokio::test]
    async fn writes_are_marked_as_the_agents() {
        let app = TestApp::with_proxy().await;
        let me = [
            ("x-auth-user", "Nikhil"),
            ("x-auth-via", "session"),
            ("x-auth-agent", "-"),
            ("x-auth-scope", "read-write"),
        ];
        app.request_with(
            Method::POST,
            "/api/v2/spaces",
            Some(json!({"id": "w", "name": "Work"})),
            &me,
        )
        .await;
        let r = call_as(
            &app,
            "oauth",
            "read-write",
            "create_task",
            json!({"title": "From Claude", "estimate": 20, "do_on": "2026-12-18"}),
        )
        .await;
        assert_eq!(r["isError"], false, "{r}");
        let (_, pulled) = app
            .request_with(Method::GET, "/api/v2/sync/pull", None, &me)
            .await;
        let title = pulled["changes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["field"] == "title")
            .unwrap();
        assert_eq!(title["agent"], "Claude");
    }

    #[tokio::test]
    async fn read_tokens_can_read_but_not_write() {
        let app = TestApp::with_proxy().await;
        let r = call_as(&app, "token", "read", "list_tasks", json!({})).await;
        assert_eq!(r["isError"], false, "{r}");
        let r = call_as(&app, "token", "read", "create_task", json!({"title": "x"})).await;
        assert_eq!(r["isError"], true);
        assert!(
            r["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("read-only")
        );
    }

    /// An agent limited to Personal, whose work shares some with Work's.
    #[tokio::test]
    async fn a_limited_agent_moves_nothing_past_its_spaces() {
        let mut app = TestApp::with_proxy().await;
        let limits: crate::mcp::AgentSpaces = "n8n=Personal;Claude=*".parse().unwrap();
        app.router = app.router.layer(axum::Extension(limits));
        seed(&app).await;
        let call = async |agent: &str, tool: &str, args: Value| -> Result<Value, String> {
            let r = crate::mcp::test::tool_as(&app, agent, tool, args).await;
            let said = r["content"][0]["text"].as_str().unwrap();
            match r["isError"] == true {
                true => Err(said.to_owned()),
                false => Ok(serde_json::from_str(said).unwrap()),
            }
        };
        let all = async |tool: &str, args: Value| call("Claude", tool, args).await.unwrap();
        let limited = async |tool: &str, args: Value| call("n8n", tool, args).await;
        let id = "00000003";

        // It keeps what it can't see when it says which spaces.
        all(
            "update_task",
            json!({"id": id, "spaces": ["Work", "Personal"]}),
        )
        .await;
        limited("update_task", json!({"id": id, "spaces": ["Personal"]}))
            .await
            .unwrap();
        let task = all("get_task", json!({"id": id})).await;
        assert_eq!(
            task["spaces"],
            json!(["Work", "Personal"]),
            "in their order"
        );
        all(
            "create_topic",
            json!({"name": "Shared", "spaces": ["Work", "Personal"]}),
        )
        .await;
        let args = json!({"topic": "Shared", "spaces": ["Personal"], "status": "active"});
        limited("update_topic", args).await.unwrap();
        let topics = all("list_topics", json!({"space": "Work"})).await;
        let shared = topics["topics"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == "Shared");
        assert_eq!(shared.unwrap()["spaces"], json!(["Work", "Personal"]));

        // A subtask would go in its parent's topic.
        let args = json!({"id": id, "topic": "Launch", "spaces": ["Personal"]});
        all("update_task", args).await;
        let args = json!({"title": "Milk", "parent": id});
        let e = limited("create_task", args).await.unwrap_err();
        assert!(e.contains("a topic you can't see"), "{e}");
        limited("update_task", json!({"id": id, "priority": "high"}))
            .await
            .unwrap();

        // Undone, another agent's move would put it back.
        all("update_task", json!({"id": id, "topic": "Shared"})).await;
        let history = limited("get_task_history", json!({"id": id}))
            .await
            .unwrap();
        let changes = history["changes"].as_array().unwrap();
        let undo = |field: &str| {
            let c = changes.iter().find(|c| c["field"] == field).unwrap();
            json!({"id": id, "change": c["change"]})
        };
        limited("undo_change", undo("priority")).await.unwrap();

        // The new card beside another goes on a canvas it can see.
        all("place_on_canvas", json!({"task": id, "topic": "Launch"})).await;
        all(
            "update_task",
            json!({"id": id, "topic": null, "spaces": ["Personal"]}),
        )
        .await;
        limited("place_on_canvas", json!({"task": id}))
            .await
            .unwrap();
        limited("create_task", json!({"title": "Eggs", "near": id}))
            .await
            .unwrap();
        let launch = all("get_canvas", json!({"topic": "Launch"})).await;
        assert!(!launch.to_string().contains("Eggs"), "{launch}");
    }
}
