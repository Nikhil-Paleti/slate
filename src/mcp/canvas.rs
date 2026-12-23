//! Tools for canvases: `get_canvas` reads one as an outline,
//! `place_on_canvas` and `remove_from_canvas` put cards on it and take them
//! off, and `create_frame` and `update_frame` group them. Agents name a canvas by its project or interest and never give
//! coordinates: a card goes to a free place, beside a card or in a frame
//! when asked.

use rusqlite::Connection;
use serde_json::{Map, Value, json};

use super::names::Names;
use super::tools::{Ctx, ToolError, ToolResult};
use super::write::in_write;
use crate::canvas::{self, CARD, FRAME_HEADER, GAP, Home, Spot};
use crate::engine::LocalWriter;
use crate::model::{Entity, HABIT_COLORS, LINK_KINDS, TASK_STATUSES};
use crate::rest;

/// The `project` and `interest` arguments that name a canvas.
pub fn home_props(what: &str) -> Map<String, Value> {
    let props = json!({
        "topic": { "type": "string", "description": format!("Topic name or id whose canvas {what}. Give this or area.") },
        "area": { "type": "string", "description": format!("Area name or id (see list_areas) whose canvas {what}. Give this or topic.") }
    });
    props.as_object().cloned().unwrap_or_default()
}

pub fn get_canvas_schema() -> Value {
    json!({
        "type": "object",
        "properties": home_props("to show"),
        "additionalProperties": false
    })
}

fn card_props(what: &str) -> Map<String, Value> {
    let mut props = home_props(&format!(
        "{what}; leave both out for the task's own topic or area"
    ));
    props.insert(
        "task".into(),
        json!({ "type": "string", "description": "The task's or note's short id, e.g. 7k3m9x2q." }),
    );
    props
}

pub fn place_on_canvas_schema() -> Value {
    let mut props = card_props("to put it on");
    props.insert("near".into(), json!({ "type": "string", "description": "Short id of a card already on the canvas to put it beside (and in that card's frame). Moves it there if it's already on the canvas." }));
    props.insert("frame".into(), json!({ "type": "string", "description": "Name or id of a frame on the canvas to put it in (see get_canvas); the frame grows if it's full. Putting a task in a lane sets its status to the lane's." }));
    props.insert("out_of_frame".into(), json!({ "type": "boolean", "description": "true takes a card out of the frame it's in, to a free place on the same canvas. Instead of near or frame." }));
    json!({ "type": "object", "properties": props, "required": ["task"],
            "additionalProperties": false })
}

pub fn remove_from_canvas_schema() -> Value {
    json!({ "type": "object", "properties": card_props("to take it off"), "required": ["task"],
            "additionalProperties": false })
}

/// A task an agent named: its row.
fn task(
    w: &LocalWriter<'_>,
    names: &Names,
    given: &Value,
    field: &str,
) -> Result<Value, ToolError> {
    let given = given
        .as_str()
        .ok_or_else(|| ToolError(format!("{field} is required, e.g. 7k3m9x2q")))?;
    names
        .find_task(w.tx(), given)?
        .ok_or_else(|| ToolError(format!("no task {given:?}")))
}

fn id_of(task: &Value) -> String {
    task["id"].as_str().unwrap_or_default().to_owned()
}

/// The canvas an agent named, or else the task's own project's or
/// interest's.
fn canvas_for(
    c: &Connection,
    names: &Names,
    args: &Value,
    task: &Value,
) -> Result<(Home, String), ToolError> {
    if !args["topic"].is_null() || !args["area"].is_null() {
        return home(c, names, args);
    }
    let key = task["short_id"].as_str().unwrap_or_default();
    let own = canvas::homes_of_task(c, &id_of(task))?
        .into_iter()
        .next()
        .ok_or_else(|| {
            ToolError(format!(
                "{key} sits in its space's Inbox; say whose canvas with topic or area"
            ))
        })?;
    let name = home_name(c, names, &own).ok_or_else(|| {
        ToolError(format!(
            "{key}'s area spans spaces you can't see; say whose canvas with topic"
        ))
    })?;
    Ok((own, name))
}

/// `place_on_canvas` inside an open write: the canvas and the task's id.
pub fn place_on_canvas_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<(Home, String, String), ToolError> {
    let t = task(w, names, &args["task"], "task")?;
    let (home, name) = canvas_for(w.tx(), names, args, &t)?;
    let canvas_id = canvas::ensure_in(w, &home)?;
    let mut spot = Spot::default();
    if !args["near"].is_null() {
        let n = task(w, names, &args["near"], "near")?;
        let on = canvas::placed(w.tx(), &canvas_id)?
            .iter()
            .any(|(id, _)| *id == id_of(&n));
        if !on {
            return Err(ToolError(format!(
                "{} isn't on {name}'s canvas; put it there first",
                n["short_id"].as_str().unwrap_or_default()
            )));
        }
        spot.near = Some(id_of(&n));
    }
    if let Some(given) = args["frame"].as_str() {
        let frames = canvas::frames(w.tx(), &canvas_id)?;
        let f = find_frame(&frames, given, &name)?;
        if let Some(lane) = &f.lane {
            if t["kind"] == "note" {
                return Err(ToolError(format!(
                    "{:?} is a lane for {lane} tasks, and a note has no status",
                    f.name
                )));
            }
            if t["status"] != lane.as_str() {
                let mut fields = rest::Fields::new();
                fields.insert("status".into(), json!(lane));
                rest::update_in(w, Entity::Task, &id_of(&t), fields)?;
            }
        }
        spot.frame = Some(f.id.clone());
    }
    if args["out_of_frame"] == true {
        if spot.near.is_some() || spot.frame.is_some() {
            return Err(ToolError(
                "out_of_frame goes without near and frame: the card gets a free place".into(),
            ));
        }
        spot.loose = true;
    }
    canvas::place_in(w, &canvas_id, &id_of(&t), &spot)?;
    Ok((home, name, id_of(&t)))
}

/// A frame an agent named, by id or name, on the canvas of `home_name`.
pub(super) fn find_frame<'a>(
    frames: &'a [canvas::Frame],
    given: &str,
    home_name: &str,
) -> Result<&'a canvas::Frame, ToolError> {
    let given = given.trim();
    let matches: Vec<&canvas::Frame> = match frames.iter().find(|f| f.id == given) {
        Some(f) => vec![f],
        None => frames
            .iter()
            .filter(|f| f.name.eq_ignore_ascii_case(given))
            .collect(),
    };
    match matches.as_slice() {
        [one] => Ok(one),
        [] => Err(ToolError(format!(
            "no frame {given:?} on {home_name}'s canvas{}; get_canvas lists them",
            super::names::did_you_mean(given, frames.iter().map(|f| f.name.as_str()))
        ))),
        _ => Err(ToolError(format!(
            "more than one frame is called {given:?}; give its id"
        ))),
    }
}

fn frame_props() -> Map<String, Value> {
    let props = json!({
        "name": { "type": "string", "description": "The frame's title, like a theme or a chapter: Basics, Papers, Pantry." },
        "color": { "type": "string", "enum": HABIT_COLORS, "description": "Its tint. Empty for none." },
        "lane": { "type": ["string", "null"], "enum": [null, "backlog", "todo", "in_progress", "done", "canceled"], "description": "Ties the frame to a task status, like a board column: a task put in it takes that status. null for a plain frame." }
    });
    props.as_object().cloned().unwrap_or_default()
}

pub fn create_frame_schema() -> Value {
    let mut props = home_props("to draw it on");
    props.extend(frame_props());
    props.insert("tasks".into(), json!({ "type": "array", "items": { "type": "string" }, "description": "Short ids of tasks and notes to put in it, in order; ones already on the canvas move in." }));
    json!({ "type": "object", "properties": props, "required": ["name"],
            "additionalProperties": false })
}

pub fn update_frame_schema() -> Value {
    let mut props = home_props("it's on");
    props.extend(frame_props());
    props.insert("frame".into(), json!({ "type": "string", "description": "The frame's current name or its id (see get_canvas)." }));
    props.insert(
        "name".into(),
        json!({ "type": "string", "description": "A new title." }),
    );
    json!({ "type": "object", "properties": props, "required": ["frame"],
            "additionalProperties": false })
}

/// The name, color and lane an agent gave, checked.
fn frame_fields(args: &Value) -> Result<Vec<(&'static str, Value)>, ToolError> {
    let mut out = Vec::new();
    match &args["name"] {
        Value::Null => {}
        Value::String(n) if !n.trim().is_empty() => out.push(("name", json!(n.trim()))),
        _ => return Err(ToolError("a frame's name is some text".into())),
    }
    match &args["color"] {
        Value::Null => {}
        Value::String(c) if HABIT_COLORS.contains(&c.as_str()) => out.push(("color", json!(c))),
        _ => {
            return Err(ToolError(format!(
                "color is one of {}",
                HABIT_COLORS[1..].join(", ")
            )));
        }
    }
    if let Some(a) = args.as_object()
        && let Some(lane) = a.get("lane")
    {
        match lane {
            Value::Null => out.push(("lane", Value::Null)),
            Value::String(l) if TASK_STATUSES.contains(&l.as_str()) => out.push(("lane", json!(l))),
            _ => {
                return Err(ToolError(format!(
                    "lane is a status ({}) or null",
                    TASK_STATUSES.join(", ")
                )));
            }
        }
    }
    Ok(out)
}

/// `create_frame` inside an open write: the canvas and the frame's id. The
/// frame goes to a free place, sized for its tasks, and they go in it.
pub fn create_frame_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<(Home, String, String), ToolError> {
    let (home, name) = home(w.tx(), names, args)?;
    let fields = frame_fields(args)?;
    if args["name"].is_null() {
        return Err(ToolError("name is required".into()));
    }
    let tasks: Vec<Value> = match &args["tasks"] {
        Value::Null => vec![],
        Value::Array(a) => a.clone(),
        _ => return Err(ToolError("tasks is a list of short ids".into())),
    };
    let canvas_id = canvas::ensure_in(w, &home)?;
    let n = tasks.len().max(1) as i64;
    let cols = n.min(3);
    let rows = (n + cols - 1) / cols;
    let size = (
        GAP + cols * (CARD.0 + GAP),
        FRAME_HEADER + rows * (CARD.1 + GAP),
    );
    let mut taken: Vec<canvas::Rect> = canvas::frames(w.tx(), &canvas_id)?
        .into_iter()
        .map(|f| f.rect)
        .collect();
    let moving: Vec<String> = tasks
        .iter()
        .filter_map(|t| t.as_str())
        .filter_map(|t| names.find_task(w.tx(), t).ok().flatten())
        .map(|t| id_of(&t))
        .collect();
    taken.extend(
        canvas::placed(w.tx(), &canvas_id)?
            .into_iter()
            .filter(|(t, _)| !moving.contains(t))
            .map(|(_, r)| r),
    );
    let rect = canvas::free_spot(&taken, size, None, None);
    let id = w.new_id();
    w.set(Entity::Frame, &id, "canvas_id", json!(canvas_id))?;
    w.set(Entity::Frame, &id, "rect", json!(rect.text()))?;
    for (field, value) in fields {
        w.set(Entity::Frame, &id, field, value)?;
    }
    let mut on = json!({ "frame": id });
    match &home {
        Home::Project(p) => on["topic"] = json!(p),
        Home::Interest(i) => on["area"] = json!(i),
    }
    for t in tasks {
        on["task"] = t;
        place_on_canvas_in(w, names, &on)?;
    }
    Ok((home, name, id))
}

/// `update_frame` inside an open write: the canvas and the frame's id.
pub fn update_frame_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<(Home, String, String), ToolError> {
    let (home, name) = home(w.tx(), names, args)?;
    let given = args["frame"]
        .as_str()
        .ok_or_else(|| ToolError("frame is required: its name or id".into()))?;
    let frames = canvas::frames(w.tx(), &home.canvas_id())?;
    let id = find_frame(&frames, given, &name)?.id.clone();
    let fields = frame_fields(args)?;
    if fields.is_empty() {
        return Err(ToolError("nothing to change".into()));
    }
    for (field, value) in fields {
        w.set(Entity::Frame, &id, field, value)?;
    }
    Ok((home, name, id))
}

/// `create_frame`.
pub async fn create_frame(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let (home, name, _) = in_write(ctx, move |w, names| create_frame_in(w, names, &args)).await?;
    show(ctx, home, name).await
}

/// `update_frame`.
pub async fn update_frame(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let (home, name, _) = in_write(ctx, move |w, names| update_frame_in(w, names, &args)).await?;
    show(ctx, home, name).await
}

/// Puts a task just made beside `near` (a short id) and links them when
/// `link` names a kind, from `near` to it. It goes on the canvas `near`
/// sits on: its own project's or interest's if `near` is there, else
/// `near`'s own, else the first.
pub fn place_new_near(
    w: &mut LocalWriter<'_>,
    names: &Names,
    task: &str,
    near: &Value,
    link: &Value,
) -> Result<(), ToolError> {
    let n = self::task(w, names, near, "near")?;
    let key = n["short_id"].as_str().unwrap_or_default().to_owned();
    let on = canvas::of_task(w.tx(), &id_of(&n))?;
    let first = |homes: Vec<Home>| homes.iter().map(Home::canvas_id).find(|c| on.contains(c));
    let canvas_id = first(canvas::homes_of_task(w.tx(), task)?)
        .or(first(canvas::homes_of_task(w.tx(), &id_of(&n))?))
        .or_else(|| on.first().cloned())
        .ok_or_else(|| {
            ToolError(format!(
                "{key} isn't on a canvas; put it on one with place_on_canvas first, or leave out near"
            ))
        })?;
    let spot = Spot {
        near: Some(id_of(&n)),
        ..Spot::default()
    };
    canvas::place_in(w, &canvas_id, task, &spot)?;
    match link {
        Value::Null => {}
        Value::String(kind) if LINK_KINDS.contains(&kind.as_str()) => {
            crate::links::save_in(w, &id_of(&n), task, kind)?;
        }
        _ => return Err(ToolError("link is blocks, relates or source".into())),
    }
    Ok(())
}

/// `remove_from_canvas` inside an open write: the canvas and the task's id.
pub fn remove_from_canvas_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<(Home, String, String), ToolError> {
    let t = task(w, names, &args["task"], "task")?;
    let (home, name) = canvas_for(w.tx(), names, args, &t)?;
    if canvas::homes_of_task(w.tx(), &id_of(&t))?.contains(&home) {
        return Err(ToolError(format!(
            "{} lives in {name}, so it always shows on its canvas",
            t["short_id"].as_str().unwrap_or_default()
        )));
    }
    if !canvas::unplace_in(w, &home.canvas_id(), &id_of(&t))? {
        return Err(ToolError(format!(
            "{} isn't on {name}'s canvas",
            t["short_id"].as_str().unwrap_or_default()
        )));
    }
    Ok((home, name, id_of(&t)))
}

/// Answers a canvas write with the canvas as it now is.
pub(super) async fn show(ctx: &Ctx<'_>, home: Home, name: String) -> ToolResult {
    let only = ctx.spaces.clone();
    ctx.engine
        .db
        .call(move |c| {
            let names = Names::load(c, only.as_deref())?;
            Ok(outline(c, &names, &home, &name))
        })
        .await?
}

/// `place_on_canvas`.
pub async fn place_on_canvas(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let (home, name, _) =
        in_write(ctx, move |w, names| place_on_canvas_in(w, names, &args)).await?;
    show(ctx, home, name).await
}

/// `remove_from_canvas`.
pub async fn remove_from_canvas(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let (home, name, _) =
        in_write(ctx, move |w, names| remove_from_canvas_in(w, names, &args)).await?;
    show(ctx, home, name).await
}

/// The canvas an agent named, and its home's name.
pub fn home(c: &Connection, names: &Names, args: &Value) -> Result<(Home, String), ToolError> {
    match (&args["topic"], &args["area"]) {
        (Value::String(p), Value::Null) => {
            let p = names.project(p, None)?;
            Ok((Home::Project(p.id.clone()), p.name.clone()))
        }
        (Value::Null, given @ Value::String(i)) => {
            let id = super::interests::link(c, names.limited, given)?;
            let id = id.as_str().unwrap_or_default().to_owned();
            let name = interest_name(c, &id)?.unwrap_or_else(|| i.clone());
            Ok((Home::Interest(id), name))
        }
        (Value::Null, Value::Null) => Err(ToolError(
            "say whose canvas: give a topic or an area".into(),
        )),
        (Value::String(_), Value::String(_)) => {
            Err(ToolError("give a topic or an area, not both".into()))
        }
        _ => Err(ToolError("topic and area are names".into())),
    }
}

fn interest_name(c: &Connection, id: &str) -> rusqlite::Result<Option<String>> {
    use rusqlite::OptionalExtension;
    c.query_row(
        "SELECT name FROM interests WHERE id = ?1 AND deleted = 0",
        [id],
        |r| r.get(0),
    )
    .optional()
}

/// A home's name, as an agent knows it, if the caller may see it.
pub fn home_name(c: &Connection, names: &Names, home: &Home) -> Option<String> {
    match home {
        Home::Project(id) => names.project_name(id).map(str::to_owned),
        Home::Interest(_) if names.limited => None,
        Home::Interest(id) => interest_name(c, id).ok().flatten(),
    }
}

/// The canvases a task sits on, as `get_task` shows them: each one's
/// project or interest, and the frame the card is in. Canvases the caller
/// can't see are left out.
pub fn of_task(c: &Connection, names: &Names, task: &str) -> rusqlite::Result<Vec<Value>> {
    let mut out = Vec::new();
    for id in canvas::of_task(c, task)? {
        let Some(home) = canvas::home_of(c, &id)? else {
            continue;
        };
        let Some(name) = home_name(c, names, &home) else {
            continue;
        };
        let mut v = match home {
            Home::Project(_) => json!({ "topic": name }),
            Home::Interest(_) => json!({ "area": name }),
        };
        let frames = canvas::frames(c, &id)?;
        let at = canvas::placed(c, &id)?
            .into_iter()
            .find(|(t, _)| t == task)
            .map(|(_, r)| r);
        if let Some(f) = at.and_then(|r| canvas::frame_holding(&frames, &r)) {
            v["frame"] = json!(f.name);
        }
        out.push(v);
    }
    Ok(out)
}

/// A canvas's outline as agents see it, tasks named by their short ids.
pub fn outline(c: &Connection, names: &Names, home: &Home, name: &str) -> Result<Value, ToolError> {
    let visible = |space: &str| names.space_key(space).is_some();
    let named = |h: &Home| home_name(c, names, h);
    let mut out = canvas::outline(c, home, &visible, &named)?;
    let (of, key) = match home {
        Home::Project(_) => ("topic", "topic"),
        Home::Interest(_) => ("area", "area"),
    };
    let o = out.as_object_mut().expect("object");
    o.insert(key.into(), json!(name));
    o.insert("of".into(), json!(of));
    Ok(out)
}

/// `get_canvas`.
pub async fn get_canvas(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let only = ctx.spaces.clone();
    ctx.engine
        .db
        .call(move |c| {
            let names = Names::load(c, only.as_deref())?;
            Ok(home(c, &names, &args).and_then(|(h, name)| outline(c, &names, &h, &name)))
        })
        .await?
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{seed, tool, tool_error};
    use crate::testutil::{TestApp, hlc_at};
    use axum::http::{Method, StatusCode};
    use serde_json::{Value, json};

    /// Sends rows from a device, as the web app would, each field in order.
    async fn push(app: &TestApp, rows: &[(&str, &str, &str, &str)]) {
        let changes: Vec<Value> = rows
            .iter()
            .enumerate()
            .map(|(n, (entity, id, field, value))| {
                json!({"entity": entity, "id": id, "field": field, "value": value,
                       "hlc": hlc_at(n as u64 + 1, "mac")})
            })
            .collect();
        let (status, out) = app
            .request_with(
                Method::POST,
                "/api/sync/push",
                Some(json!({"client_id": "mac", "changes": changes})),
                &crate::mcp::test::ME,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{out}");
        assert!(
            out["results"]
                .as_array()
                .unwrap()
                .iter()
                .all(|r| r["result"] == "accepted"),
            "{out}"
        );
    }

    /// A task made over REST.
    async fn task(app: &TestApp, body: Value) {
        let (status, out) = app
            .request_with(
                Method::POST,
                "/api/tasks",
                Some(body),
                &crate::mcp::test::ME,
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{out}");
    }

    #[tokio::test]
    async fn an_agent_s_new_work_goes_on_its_home_canvas() {
        let app = TestApp::new().await;
        seed(&app).await;
        tool(
            &app,
            "create_task",
            json!({"space": "WRK", "title": "Plan the demo", "topic": "Launch"}),
        )
        .await;
        tool(
            &app,
            "create_task",
            json!({"space": "WRK", "title": "Book the room", "topic": "Launch", "parent": "00000004"}),
        )
        .await;
        let r = rects(&app).await;
        let row = |id: &str| -> Vec<i64> {
            let id = r
                .keys()
                .find(|k| k.as_str() == id)
                .cloned()
                .unwrap_or_default();
            r[&id].split(',').map(|n| n.parse().unwrap()).collect()
        };
        let ids: Vec<String> = app
            .engine
            .db
            .call(|c| {
                let mut s = c.prepare("SELECT id FROM tasks WHERE title IN ('Plan the demo', 'Book the room') ORDER BY number")?;
                let ids = s.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
                Ok(ids)
            })
            .await
            .unwrap();
        let (parent, sub) = (row(&ids[0]), row(&ids[1]));
        assert_eq!(
            sub[0], parent[0],
            "the subtask sits under its parent: {r:?}"
        );
        assert!(sub[1] > parent[1], "{r:?}");
    }

    #[tokio::test]
    async fn all_the_work_homed_here_is_on_the_canvas() {
        let app = TestApp::new().await;
        seed(&app).await;
        let out = tool(&app, "get_canvas", json!({"topic": "Launch"})).await;
        assert_eq!(out["topic"], "Launch");
        assert_eq!(out["frames"], json!([]));
        // Done work too; the app lays out what it hasn't placed yet.
        assert_eq!(
            out["cards"],
            json!([
                {"task": "00000001", "title": "Fix login bug", "status": "backlog"},
                {"task": "00000002", "title": "Write launch post", "status": "done"}
            ])
        );
        assert!(out.get("unplaced").is_none(), "{out}");

        let e = tool_error(&app, "get_canvas", json!({})).await;
        assert!(e.contains("give a topic or an area"), "{e}");
        let e = tool_error(&app, "get_canvas", json!({"topic": "Lanch"})).await;
        assert!(e.contains("Launch"), "suggests the right one: {e}");
    }

    #[tokio::test]
    async fn subtasks_follow_their_parent_and_go_on_under_it() {
        let app = TestApp::new().await;
        seed(&app).await;
        task(&app, json!({"id": "a1", "space_id": "w", "title": "Repro on Safari", "project_id": "launch", "parent_id": "a"})).await;
        task(&app, json!({"id": "a2", "space_id": "w", "title": "Patch the cookie", "project_id": "launch", "parent_id": "a"})).await;
        let out = tool(&app, "get_canvas", json!({"topic": "Launch"})).await;
        let keys: Vec<&str> = out["cards"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["task"].as_str().unwrap())
            .collect();
        assert_eq!(keys, ["00000001", "00000004", "00000005", "00000002"]);
        assert_eq!(out["cards"][0]["subtasks"], "0/2");
        assert_eq!(out["cards"][1]["parent"], "00000001");

        tool(
            &app,
            "place_on_canvas",
            json!({"task": "00000001", "topic": "Launch"}),
        )
        .await;
        tool(
            &app,
            "place_on_canvas",
            json!({"task": "00000004", "topic": "Launch"}),
        )
        .await;
        tool(
            &app,
            "place_on_canvas",
            json!({"task": "00000005", "topic": "Launch"}),
        )
        .await;
        let r = rects(&app).await;
        let row = |id: &str| -> Vec<i64> { r[id].split(',').map(|n| n.parse().unwrap()).collect() };
        let (parent, first, second) = (row("a"), row("a1"), row("a2"));
        assert_eq!(first[0], parent[0], "under it: {r:?}");
        assert!(first[1] > parent[1], "{r:?}");
        assert_eq!(second[0], parent[0], "{r:?}");
        assert!(
            second[1] > first[1],
            "the next one goes further down: {r:?}"
        );
    }

    #[tokio::test]
    async fn archived_work_is_off_the_canvas_until_it_is_back() {
        let app = TestApp::new().await;
        seed(&app).await;
        let cards = async |app: &TestApp| {
            let out = tool(app, "get_canvas", json!({"project": "Launch"})).await;
            out["cards"].as_array().unwrap().len()
        };
        assert_eq!(cards(&app).await, 2);
        for (archived_at, left) in [(json!(1_800_000_000_000_i64), 1), (json!(null), 2)] {
            let (status, out) = app
                .request_with(
                    Method::PATCH,
                    "/api/tasks/00000001",
                    Some(json!({ "archived_at": archived_at })),
                    &crate::mcp::test::ME,
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{out}");
            assert_eq!(cards(&app).await, left);
        }
    }

    #[tokio::test]
    async fn the_outline_puts_cards_in_their_frames_and_lists_links() {
        let app = TestApp::new().await;
        seed(&app).await;
        task(&app, json!({"id": "d", "space_id": "w", "title": "Read the RFC", "kind": "note", "project_id": "launch"})).await;
        push(
            &app,
            &[
                ("canvas", "canvas_launch", "project_id", "launch"),
                ("frame", "f", "canvas_id", "canvas_launch"),
                ("frame", "f", "name", "Reading"),
                ("frame", "f", "rect", "0,0,600,400"),
                ("placement", "pa", "canvas_id", "canvas_launch"),
                ("placement", "pa", "task_id", "a"),
                ("placement", "pa", "rect", "800,0,232,96"),
                ("placement", "pd", "canvas_id", "canvas_launch"),
                ("placement", "pd", "task_id", "d"),
                ("placement", "pd", "rect", "24,40,0,0"),
            ],
        )
        .await;

        tool(
            &app,
            "link_tasks",
            json!({"from": "00000004", "to": "00000001", "kind": "source"}),
        )
        .await;
        tool(
            &app,
            "link_tasks",
            json!({"from": "00000001", "to": "00000003", "kind": "blocks"}),
        )
        .await;
        let out = tool(&app, "get_canvas", json!({"topic": "Launch"})).await;
        assert_eq!(
            out["frames"],
            json!([{"frame": "f", "name": "Reading", "cards": [
                {"task": "00000004", "title": "Read the RFC", "kind": "note"}
            ]}])
        );
        assert_eq!(
            out["cards"],
            json!([
                {"task": "00000001", "title": "Fix login bug", "status": "backlog"},
                {"task": "00000002", "title": "Write launch post", "status": "done"}
            ])
        );
        assert_eq!(
            out["links"],
            json!([
                {"from": "00000004", "kind": "source", "to": "00000001"},
                {"from": "00000001", "kind": "blocks", "to": "00000003", "off_canvas": true}
            ])
        );
    }

    #[tokio::test]
    async fn cards_go_to_a_free_place_beside_a_card_or_in_a_frame() {
        let app = TestApp::new().await;
        seed(&app).await;
        for (id, title) in [
            ("n1", "Attention"),
            ("n2", "Softmax"),
            ("n3", "Positional encoding"),
        ] {
            task(&app, json!({"id": id, "space_id": "w", "title": title, "kind": "note", "project_id": "launch"})).await;
        }
        // Its own project's canvas by default; the canvas is made on first use.
        let out = tool(&app, "place_on_canvas", json!({"task": "00000004"})).await;
        assert_eq!(out["topic"], "Launch");
        assert_eq!(
            out["cards"][0],
            json!({"task": "00000004", "title": "Attention", "kind": "note"}),
            "placed cards come first"
        );
        tool(
            &app,
            "place_on_canvas",
            json!({"task": "00000005", "near": "00000004"}),
        )
        .await;
        let rects = rects(&app).await;
        assert_eq!(rects["n1"], "0,0,232,0");
        assert_eq!(rects["n2"], "256,0,232,0", "right of 00000004");
        // Placing again with nothing asked leaves it where it is.
        tool(&app, "place_on_canvas", json!({"task": "00000005"})).await;
        assert_eq!(rects_of(&app, "n2").await, "256,0,232,0");

        // A frame by name, too small: it grows to hold the card.
        push(
            &app,
            &[
                ("frame", "f", "canvas_id", "canvas_launch"),
                ("frame", "f", "name", "Basics"),
                ("frame", "f", "rect", "0,400,280,208"),
            ],
        )
        .await;
        tool(
            &app,
            "place_on_canvas",
            json!({"task": "00000006", "frame": "basics"}),
        )
        .await;
        tool(
            &app,
            "place_on_canvas",
            json!({"task": "00000004", "frame": "Basics"}),
        )
        .await;
        let out = tool(&app, "get_canvas", json!({"topic": "Launch"})).await;
        assert_eq!(
            out["frames"][0]["cards"],
            json!([
                {"task": "00000006", "title": "Positional encoding", "kind": "note"},
                {"task": "00000004", "title": "Attention", "kind": "note"}
            ])
        );
        let frame: String = app
            .engine
            .db
            .call(|c| Ok(c.query_row("SELECT rect FROM frames WHERE id = 'f'", [], |r| r.get(0))?))
            .await
            .unwrap();
        assert_eq!(frame, "0,400,280,352", "grew a row");
        // Beside a card in a frame lands in that frame.
        tool(
            &app,
            "place_on_canvas",
            json!({"task": "00000001", "near": "00000006"}),
        )
        .await;
        let out = tool(&app, "get_canvas", json!({"topic": "Launch"})).await;
        assert_eq!(
            out["frames"][0]["cards"].as_array().unwrap().len(),
            3,
            "{out}"
        );

        let e = tool_error(
            &app,
            "place_on_canvas",
            json!({"task": "00000002", "frame": "Basiks"}),
        )
        .await;
        assert!(e.contains("no frame") && e.contains("Basics"), "{e}");
        let e = tool_error(
            &app,
            "place_on_canvas",
            json!({"task": "00000002", "near": "00000002"}),
        )
        .await;
        assert!(e.contains("isn't on Launch's canvas"), "{e}");
        let e = tool_error(&app, "place_on_canvas", json!({"task": "00000003"})).await;
        assert!(e.contains("Inbox"), "{e}");
    }

    async fn rects(app: &TestApp) -> std::collections::HashMap<String, String> {
        app.engine
            .db
            .call(|c| {
                let mut stmt =
                    c.prepare("SELECT task_id, rect FROM placements WHERE deleted = 0")?;
                let rows = stmt
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect::<Result<_, _>>()?;
                Ok(rows)
            })
            .await
            .unwrap()
    }

    async fn rects_of(app: &TestApp, task: &str) -> String {
        rects(app).await[task].clone()
    }

    #[tokio::test]
    async fn a_lane_sets_the_status_and_takes_no_notes() {
        let app = TestApp::new().await;
        seed(&app).await;
        task(&app, json!({"id": "n", "space_id": "w", "title": "Idea", "kind": "note", "project_id": "launch"})).await;
        push(
            &app,
            &[
                ("canvas", "canvas_launch", "project_id", "launch"),
                ("frame", "done", "canvas_id", "canvas_launch"),
                ("frame", "done", "name", "Done"),
                ("frame", "done", "lane", "done"),
                ("frame", "done", "rect", "0,0,280,600"),
            ],
        )
        .await;
        tool(
            &app,
            "place_on_canvas",
            json!({"task": "00000001", "frame": "Done"}),
        )
        .await;
        let t = tool(&app, "get_task", json!({"id": "00000001"})).await;
        assert_eq!(t["status"], "done");
        let e = tool_error(
            &app,
            "place_on_canvas",
            json!({"task": "00000004", "frame": "Done"}),
        )
        .await;
        assert!(e.contains("a note has no status"), "{e}");
    }

    #[tokio::test]
    async fn a_card_comes_off_another_canvas_but_not_its_own() {
        let app = TestApp::new().await;
        seed(&app).await;
        tool(&app, "create_area", json!({"name": "Rust"})).await;
        tool(&app, "place_on_canvas", json!({"task": "00000001"})).await;
        // The same task on an interest's canvas shows where it lives.
        let out = tool(
            &app,
            "place_on_canvas",
            json!({"task": "00000001", "area": "Rust"}),
        )
        .await;
        assert_eq!(out["area"], "Rust");
        assert_eq!(out["cards"][0]["lives_in"], "Launch");
        // Its own project's canvas always shows it; the other one can let it go.
        let e = tool_error(&app, "remove_from_canvas", json!({"task": "00000001"})).await;
        assert!(e.contains("always shows on its canvas"), "{e}");
        let out = tool(
            &app,
            "remove_from_canvas",
            json!({"task": "00000001", "area": "Rust"}),
        )
        .await;
        assert_eq!(out["cards"], json!([]));
        let out = tool(&app, "get_canvas", json!({"topic": "Launch"})).await;
        assert_eq!(
            out["cards"][0]["task"], "00000001",
            "still on its own canvas"
        );
        let e = tool_error(
            &app,
            "remove_from_canvas",
            json!({"task": "00000001", "area": "Rust"}),
        )
        .await;
        assert!(e.contains("isn't on Rust's canvas"), "{e}");
    }

    /// What an interest's canvas shows: each card's short id.
    async fn on(app: &TestApp, home: Value) -> Vec<String> {
        let out = tool(app, "get_canvas", home).await;
        let frames = out["frames"].as_array().unwrap().iter();
        let mut keys: Vec<String> = frames
            .flat_map(|f| f["cards"].as_array().unwrap().iter())
            .chain(out["cards"].as_array().unwrap().iter())
            .map(|c| c["task"].as_str().unwrap().to_owned())
            .collect();
        keys.sort();
        keys
    }

    #[tokio::test]
    async fn work_put_in_an_area_has_a_card_on_its_canvas() {
        let app = TestApp::new().await;
        seed(&app).await;
        for a in ["rust", "gpu", "home"] {
            app.area(a).await;
        }
        let patch = async |at: &str, body: Value| {
            let (status, out) = app.request(axum::http::Method::PATCH, at, Some(body)).await;
            assert!(status.is_success(), "{out}");
        };
        // Launch is in Rust and GPU. Its tasks show on its own canvas, not theirs.
        patch("/api/projects/launch", json!({"areas": ["rust", "gpu"]})).await;
        assert_eq!(
            on(&app, json!({"topic": "Launch"})).await,
            ["00000001", "00000002"]
        );
        assert!(on(&app, json!({"area": "rust"})).await.is_empty());

        // One put in Home too, by hand, has a card on both.
        patch("/api/tasks/a", json!({"areas": ["home"]})).await;
        assert_eq!(on(&app, json!({"area": "home"})).await, ["00000001"]);
        // As has one in two areas and no topic; its subtask goes with it
        // only where it was put itself, and stands on its own there.
        patch(
            "/api/tasks/c",
            json!({"areas": ["rust", "home"], "estimate": 30}),
        )
        .await;
        app.post(
            "/api/tasks",
            json!({"id": "k", "space_id": "p", "title": "Milk", "parent_id": "c", "areas": ["gpu", "home"]}),
        )
        .await;
        assert_eq!(on(&app, json!({"area": "rust"})).await, ["00000003"]);
        assert_eq!(on(&app, json!({"area": "gpu"})).await, ["00000004"]);
        assert_eq!(
            on(&app, json!({"area": "home"})).await,
            ["00000001", "00000003", "00000004"]
        );

        // A lane on one canvas sets the status; the card on the other stays put.
        for (home, lane) in [("rust", "todo"), ("home", "in_progress")] {
            tool(
                &app,
                "create_frame",
                json!({"area": home, "name": lane, "lane": lane}),
            )
            .await;
        }
        tool(
            &app,
            "place_on_canvas",
            json!({"task": "00000003", "area": "rust", "frame": "todo"}),
        )
        .await;
        tool(
            &app,
            "place_on_canvas",
            json!({"task": "00000003", "area": "home", "frame": "in_progress"}),
        )
        .await;
        let out = tool(&app, "get_canvas", json!({"area": "rust"})).await;
        assert_eq!(out["frames"][0]["cards"][0]["task"], "00000003");
        assert_eq!(out["frames"][0]["cards"][0]["status"], "in_progress");

        // Its own on both, so neither lets it go.
        for home in ["rust", "home"] {
            let e = tool_error(
                &app,
                "remove_from_canvas",
                json!({"task": "00000003", "area": home}),
            )
            .await;
            assert!(e.contains("always shows on its canvas"), "{e}");
        }
        // Out of an area, its card goes and its links stay.
        tool(
            &app,
            "link_tasks",
            json!({"from": "00000003", "to": "00000004", "kind": "blocks"}),
        )
        .await;
        patch("/api/tasks/c", json!({"areas": ["home"]})).await;
        assert!(on(&app, json!({"area": "rust"})).await.is_empty());
        let out = tool(&app, "get_canvas", json!({"area": "home"})).await;
        assert_eq!(
            out["links"],
            json!([{"from": "00000003", "kind": "blocks", "to": "00000004"}])
        );
        // An archived or deleted area leaves its card on the others'.
        patch("/api/interests/gpu", json!({"state": "archived"})).await;
        app.request(axum::http::Method::DELETE, "/api/interests/rust", None)
            .await;
        assert_eq!(
            on(&app, json!({"area": "home"})).await,
            ["00000001", "00000003", "00000004"]
        );
    }

    #[tokio::test]
    async fn cards_go_on_in_a_batch() {
        let app = TestApp::new().await;
        seed(&app).await;
        tool(
            &app,
            "batch",
            json!({"steps": [
                {"tool": "create_task", "args": {"space": "WRK", "title": "Paper notes", "kind": "note", "topic": "Launch"}, "as": "p"},
                {"tool": "place_on_canvas", "args": {"task": "@p"}},
                {"tool": "create_task", "args": {"space": "WRK", "title": "Try it", "topic": "Launch"}, "as": "t"},
                {"tool": "place_on_canvas", "args": {"task": "@t", "near": "@p"}},
                {"tool": "link_tasks", "args": {"from": "@p", "to": "@t", "kind": "source"}}
            ]}),
        )
        .await;
        let out = tool(&app, "get_canvas", json!({"topic": "Launch"})).await;
        // The two new ones, and the project's own two from before.
        assert_eq!(out["cards"].as_array().unwrap().len(), 4, "{out}");
        assert_eq!(
            out["links"],
            json!([{"from": "00000004", "kind": "source", "to": "00000005"}])
        );
    }

    #[tokio::test]
    async fn limited_agents_use_project_canvases_only() {
        let mut app = TestApp::with_proxy().await;
        app.router = app.router.layer(axum::Extension(
            "n8n=WRK;Claude=*"
                .parse::<crate::mcp::AgentSpaces>()
                .unwrap(),
        ));
        seed(&app).await;
        let r =
            crate::mcp::test::tool_as(&app, "Claude", "create_area", json!({"name": "Rust"})).await;
        assert_eq!(r["isError"], false, "{r}");
        let r = crate::mcp::test::tool_as(
            &app,
            "Claude",
            "place_on_canvas",
            json!({"task": "00000003", "area": "Rust"}),
        )
        .await;
        assert_eq!(r["isError"], false, "{r}");
        let r =
            crate::mcp::test::tool_as(&app, "n8n", "place_on_canvas", json!({"task": "00000001"}))
                .await;
        assert_eq!(r["isError"], false, "{r}");
        let r = crate::mcp::test::tool_as(&app, "n8n", "get_canvas", json!({"area": "Rust"})).await;
        assert_eq!(r["isError"], true, "{r}");
        let r = crate::mcp::test::tool_as(
            &app,
            "n8n",
            "place_on_canvas",
            json!({"task": "00000003", "topic": "Launch"}),
        )
        .await;
        assert_eq!(r["isError"], true, "00000003 is out of sight: {r}");
    }

    #[tokio::test]
    async fn frames_are_drawn_with_their_cards_and_renamed() {
        let app = TestApp::new().await;
        seed(&app).await;
        for (id, title) in [("n1", "Attention"), ("n2", "Softmax")] {
            task(&app, json!({"id": id, "space_id": "w", "title": title, "kind": "note", "project_id": "launch"})).await;
        }
        tool(&app, "place_on_canvas", json!({"task": "00000001"})).await;
        let out = tool(
            &app,
            "create_frame",
            json!({"topic": "Launch", "name": "Transformers", "color": "blue", "tasks": ["00000004", "00000005"]}),
        )
        .await;
        let f = &out["frames"][0];
        assert_eq!(f["name"], "Transformers");
        assert_eq!(f["color"], "blue");
        assert_eq!(f["cards"].as_array().unwrap().len(), 2, "{out}");
        assert_eq!(
            out["cards"][0]["task"], "00000001",
            "the loose card stays out of it"
        );
        let id = f["frame"].as_str().unwrap().to_owned();

        let out = tool(
            &app,
            "update_frame",
            json!({"topic": "Launch", "frame": "transformers", "name": "Attention papers", "lane": null}),
        )
        .await;
        assert_eq!(out["frames"][0]["name"], "Attention papers");
        assert_eq!(out["frames"][0]["frame"], id.as_str());

        // A second frame lands clear of the first, and an empty one is one card big.
        let out = tool(
            &app,
            "create_frame",
            json!({"topic": "Launch", "name": "Later"}),
        )
        .await;
        assert_eq!(out["frames"].as_array().unwrap().len(), 2);
        let rects: Vec<String> = app
            .engine
            .db
            .call(|c| {
                let mut stmt = c.prepare("SELECT rect FROM frames ORDER BY created_at")?;
                let rows = stmt
                    .query_map([], |r| r.get(0))?
                    .collect::<Result<_, _>>()?;
                Ok(rows)
            })
            .await
            .unwrap();
        let a = crate::canvas::Rect::parse(&rects[0]).unwrap();
        let b = crate::canvas::Rect::parse(&rects[1]).unwrap();
        assert!(
            a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y,
            "{a:?} {b:?}"
        );
        assert_eq!((b.w, b.h), (280, 200));

        let e = tool_error(
            &app,
            "update_frame",
            json!({"topic": "Launch", "frame": "Later"}),
        )
        .await;
        assert!(e.contains("nothing to change"), "{e}");
        let e = tool_error(
            &app,
            "update_frame",
            json!({"topic": "Launch", "frame": "Later", "color": "mauve"}),
        )
        .await;
        assert!(e.contains("color is one of"), "{e}");
        let e = tool_error(&app, "create_frame", json!({"topic": "Launch"})).await;
        assert!(e.contains("name"), "{e}");
    }

    #[tokio::test]
    async fn a_card_comes_out_of_its_frame_and_a_frame_comes_off() {
        let app = TestApp::new().await;
        seed(&app).await;
        let frame = json!({"topic": "Launch", "name": "Now", "tasks": ["00000001", "00000002"]});
        tool(&app, "create_frame", frame).await;
        let inside = |out: &Value| out["frames"][0]["cards"].as_array().map(Vec::len);
        let out = json!({"task": "00000001", "out_of_frame": true});
        let canvas = tool(&app, "place_on_canvas", out.clone()).await;
        assert_eq!(inside(&canvas), Some(1), "{canvas}");
        assert_eq!(canvas["cards"][0]["task"], "00000001");
        // Out already, so it stays where it is.
        let at = rects_of(&app, "a").await;
        tool(&app, "place_on_canvas", out).await;
        assert_eq!(rects_of(&app, "a").await, at);
        let both = json!({"task": "00000001", "out_of_frame": true, "frame": "Now"});
        let msg = tool_error(&app, "place_on_canvas", both).await;
        assert!(msg.contains("without near and frame"), "{msg}");

        let gone = json!({"topic": "Launch", "frame": "now"});
        let canvas = tool(&app, "delete_frame", gone.clone()).await;
        assert_eq!(canvas["frames"], json!([]));
        assert_eq!(canvas["cards"].as_array().map(Vec::len), Some(2));
        let msg = tool_error(&app, "delete_frame", gone.clone()).await;
        assert!(msg.starts_with("no frame"), "{msg}");
        let mut back = gone;
        back["restore"] = json!(true);
        let canvas = tool(&app, "delete_frame", back.clone()).await;
        assert_eq!(inside(&canvas), Some(1), "{canvas}");
        let msg = tool_error(&app, "delete_frame", back).await;
        assert!(msg.starts_with("no removed frame"), "{msg}");
    }

    #[tokio::test]
    async fn a_batch_draws_a_lane_and_fills_it() {
        let app = TestApp::new().await;
        seed(&app).await;
        let out = tool(
            &app,
            "batch",
            json!({"steps": [
                {"tool": "create_frame", "args": {"topic": "Launch", "name": "Doing", "lane": "in_progress"}, "as": "doing"},
                {"tool": "update_task", "args": {"id": "00000001", "estimate": "1h"}},
                {"tool": "place_on_canvas", "args": {"task": "00000001", "frame": "@doing"}}
            ]}),
        )
        .await;
        assert!(out.to_string().contains("in_progress"), "{out}");
        let out = tool(&app, "get_canvas", json!({"topic": "Launch"})).await;
        assert_eq!(out["frames"][0]["lane"], "in_progress");
        assert_eq!(out["frames"][0]["cards"][0]["status"], "in_progress");
    }

    #[tokio::test]
    async fn a_new_note_grows_the_canvas_beside_another_and_links_to_it() {
        let app = TestApp::new().await;
        seed(&app).await;
        tool(&app, "create_area", json!({"name": "Rust"})).await;
        let paper = tool(
            &app,
            "create_task",
            json!({"space": "PER", "title": "Ownership chapter", "kind": "note", "areas": ["Rust"]}),
        )
        .await;
        assert_eq!(paper["id"], "00000004");
        tool(&app, "place_on_canvas", json!({"task": "00000004"})).await;
        let next = tool(
            &app,
            "create_task",
            json!({"space": "PER", "title": "Borrowing rules", "kind": "note", "areas": ["Rust"],
                   "near": "00000004", "link": "source"}),
        )
        .await;
        assert_eq!(
            next["links"],
            json!([{"role": "came_from", "task": "00000004", "title": "Ownership chapter"}])
        );
        let out = tool(&app, "get_canvas", json!({"area": "Rust"})).await;
        assert_eq!(
            out["cards"],
            json!([
                {"task": "00000004", "title": "Ownership chapter", "kind": "note"},
                {"task": "00000005", "title": "Borrowing rules", "kind": "note"}
            ])
        );
        assert_eq!(
            out["links"],
            json!([{"from": "00000004", "kind": "source", "to": "00000005"}])
        );
        assert_eq!(rects(&app).await.len(), 2);

        // A task homed elsewhere goes on the canvas near sits on.
        tool(
            &app,
            "create_task",
            json!({"space": "WRK", "title": "Write a borrow checker post", "topic": "Launch", "near": "00000005"}),
        )
        .await;
        let out = tool(&app, "get_canvas", json!({"area": "Rust"})).await;
        assert_eq!(out["cards"][2]["lives_in"], "Launch", "{out}");

        let e = tool_error(
            &app,
            "create_task",
            json!({"space": "WRK", "title": "Nowhere", "topic": "Launch", "near": "00000001"}),
        )
        .await;
        assert!(e.contains("isn't on a canvas"), "{e}");
        let e = tool_error(
            &app,
            "create_task",
            json!({"space": "WRK", "title": "Nowhere", "topic": "Launch", "link": "relates"}),
        )
        .await;
        assert!(e.contains("link needs near"), "{e}");
        // Nothing was made by the failed calls.
        let t = tool(&app, "list_tasks", json!({"query": "Nowhere"})).await;
        assert!(!t.to_string().contains("Nowhere\""), "{t}");
    }

    #[tokio::test]
    async fn a_task_shows_the_canvases_it_sits_on() {
        let app = TestApp::new().await;
        seed(&app).await;
        tool(&app, "create_area", json!({"name": "Rust"})).await;
        let t = tool(&app, "get_task", json!({"id": "00000001"})).await;
        assert!(t.get("canvases").is_none(), "{t}");
        tool(
            &app,
            "create_frame",
            json!({"topic": "Launch", "name": "Now", "tasks": ["00000001"]}),
        )
        .await;
        tool(
            &app,
            "place_on_canvas",
            json!({"task": "00000001", "area": "Rust"}),
        )
        .await;
        let t = tool(&app, "get_task", json!({"id": "00000001"})).await;
        assert_eq!(
            t["canvases"],
            json!([{"topic": "Launch", "frame": "Now"}, {"area": "Rust"}])
        );
    }
}
