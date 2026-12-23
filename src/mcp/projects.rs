//! Tools for projects and labels.

use serde_json::{Value, json};

use super::names::Names;
use super::tools::{Ctx, ToolError, ToolResult};
use super::write::in_write;
use crate::engine::LocalWriter;
use crate::model::{Entity, HABIT_COLORS};
use crate::rest::{self, Fields};

const PROJECT_STATUS: [&str; 5] = ["planned", "active", "paused", "done", "canceled"];

pub fn list_projects_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "space": { "type": "string", "description": "Space key or name. Default: every space." },
            "closed": { "type": "boolean", "description": "true lists only the closed ones, false (the default) only those that aren't." }
        },
        "additionalProperties": false
    })
}

/// The schema of a topic's `color`.
fn color_schema() -> Value {
    json!({ "type": "string", "enum": HABIT_COLORS, "description": "Its own color, which the app takes on while the topic is open. \"\" for its main area's." })
}

pub fn create_project_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "space": { "type": "string", "description": "Space key or name." },
            "name": { "type": "string" },
            "description": { "type": "string", "description": "Markdown." },
            "status": { "type": "string", "enum": PROJECT_STATUS, "description": "Default planned." },
            "color": color_schema(),
            "areas": super::interests::areas_schema("the areas the topic goes in, one or more. Its color comes from the main one, and its time counts there.")
        },
        "required": ["space", "name", "areas"],
        "additionalProperties": false
    })
}

pub fn update_project_schema() -> Value {
    let mut schema = json!({
        "type": "object",
        "properties": {
            "topic": { "type": "string", "description": "The topic's name or id." },
            "space": { "type": "string", "description": "Space key, only needed if two topics share the name." },
            "name": { "type": "string", "description": "A new name." },
            "description": { "type": "string", "description": "Markdown." },
            "status": { "type": "string", "enum": PROJECT_STATUS },
            "color": color_schema(),
            "areas": super::interests::areas_schema("every area the topic is in, replacing the ones before. It needs at least one."),
            "add_areas": { "type": "array", "items": { "type": "string" }, "description": "Area names to put it in as well, keeping the others." },
            "remove_areas": { "type": "array", "items": { "type": "string" }, "description": "Area names to take it out of." },
            "closed": { "type": "boolean", "description": "true closes it, for a topic that's finished: its status becomes done and it leaves lists and get_context with everything in it, which stays as it is, searchable and counted. false reopens it as active, with its main area if every one it's in is closed." }
        },
        "required": ["topic"],
        "additionalProperties": false
    });
    if let Some(props) = schema["properties"].as_object_mut() {
        props.extend(super::order::topic_props());
    }
    schema
}

pub fn create_label_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "name": { "type": "string" },
            "space": { "type": "string", "description": "Space key or name. Leave out for a label every space can use." },
            "color": { "type": "string", "description": "#rrggbb. Leave it out for the colour the app would pick for the name." }
        },
        "required": ["name"],
        "additionalProperties": false
    })
}

/// The text fields an agent may set on a project.
fn text_fields(args: &Value) -> Result<Fields, ToolError> {
    let mut f = Fields::new();
    for key in ["name", "description", "status", "color"] {
        match &args[key] {
            Value::Null => {}
            Value::String(s) => {
                f.insert(key.into(), json!(s.trim()));
            }
            _ => return Err(ToolError(format!("{key} must be text"))),
        }
    }
    if f.get("name").is_some_and(|n| n == "") {
        return Err(ToolError("name can't be empty".into()));
    }
    Ok(f)
}

/// A project as agents see it, with its progress.
pub fn project_view(c: &rusqlite::Connection, id: &str) -> rusqlite::Result<Value> {
    let names = Names::load(c, None)?;
    c.query_row(
        &format!(
            "SELECT p.name, p.status, p.space_id, p.description, 
                    (SELECT json_group_array(n.name ORDER BY a.key) FROM json_each({areas}) a
                     JOIN interests n ON n.id = a.value),
                    count(i.id) FILTER (WHERE i.status = 'done'),
                    count(i.id) FILTER (WHERE i.status != 'canceled'), {archived}, p.color
             FROM projects p LEFT JOIN tasks i ON i.project_id = p.id AND i.deleted = 0 AND i.kind = 'task'
             WHERE p.id = ?1 GROUP BY p.id",
            areas = crate::areas::topic_all("p"),
            archived = crate::archive::project_sql("p")
        ),
        [id],
        |r| {
            let space: Option<String> = r.get(2)?;
            let mut v = json!({
                "id": id,
                "name": r.get::<_, String>(0)?,
                "space": space.as_deref().and_then(|s| names.space_key(s)),
                "status": r.get::<_, String>(1)?,
                "description": r.get::<_, String>(3)?,
                "areas": serde_json::from_str::<Value>(&r.get::<_, String>(4)?).unwrap_or_default(),
                "done": r.get::<_, i64>(5)?,
                "total": r.get::<_, i64>(6)?,
            });
            let color: String = r.get(8)?;
            if !color.is_empty() {
                v["color"] = json!(color);
            }
            if r.get::<_, bool>(7)? || matches!(v["status"].as_str(), Some("done" | "canceled")) {
                v["closed"] = json!(true);
            }
            Ok(v)
        },
    )
}

async fn show_project(ctx: &Ctx<'_>, id: String) -> ToolResult {
    Ok(ctx
        .engine
        .db
        .call(move |c| Ok(project_view(c, &id)?))
        .await?)
}

/// `create_project` inside an open write: the new project's id.
pub fn create_project_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<String, ToolError> {
    let space = names
        .space(args["space"].as_str().unwrap_or_default())?
        .id
        .clone();
    let mut f = text_fields(args)?;
    if !f.contains_key("name") {
        return Err(ToolError("name is required".into()));
    }
    if names.has_project(f["name"].as_str().unwrap_or_default(), Some(&space)) {
        return Err(ToolError(
            "that space already has a topic with this name".into(),
        ));
    }
    f.insert("space_id".into(), json!(space));
    let areas = super::interests::area_ids(w.tx(), names, &args["areas"], "areas")?;
    f.insert("areas".into(), json!(areas));
    let defaults = [
        ("description", json!("")),
        ("color", json!("")),
        ("status", json!(crate::defaults::PROJECT_STATUS)),
        ("position", json!("")),
        ("deleted", json!(false)),
    ];
    f.insert("id".into(), json!(w.new_id()));
    let (id, fields) = rest::prepare(f, &defaults, &["space_id", "name"])?;
    rest::insert_in(w, Entity::Project, &id, fields)?;
    Ok(id)
}

/// `update_project` inside an open write: the project's id.
pub fn update_project_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<String, ToolError> {
    let space = match args["space"].as_str() {
        Some(s) => Some(names.space(s)?.id.clone()),
        None => None,
    };
    let id = names
        .project(args["topic"].as_str().unwrap_or_default(), space.as_deref())?
        .id
        .clone();
    let mut f = text_fields(args)?;
    if let Some(areas) = args.get("areas") {
        let ids = super::interests::area_ids(w.tx(), names, areas, "areas")?;
        f.insert("areas".into(), json!(ids));
    }
    let now = rest::projects::read(w.tx(), &id)?.map_or(Value::Null, |p| p["areas"].clone());
    super::interests::add_and_remove(w.tx(), names, args, &now, &mut f)?;
    if let Some(closed) = args.get("closed") {
        f.insert("closed".into(), closed.clone());
    }
    if f.is_empty() && !super::order::asked(args) {
        return Err(ToolError("nothing to change".into()));
    }
    if !f.is_empty() {
        rest::update_in(w, Entity::Project, &id, f)?;
    }
    super::order::place_topic_in(w, names, &id, args)?;
    Ok(id)
}

/// `create_label` inside an open write: the label as agents see it.
pub fn create_label_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<Value, ToolError> {
    let name = args["name"].as_str().map(str::trim).unwrap_or_default();
    if name.is_empty() {
        return Err(ToolError("name is required".into()));
    }
    let space = match args["space"].as_str() {
        Some(s) => Some(names.space(s)?),
        None if names.limited => {
            return Err(ToolError(
                "you may only make labels in your own spaces; give a space".into(),
            ));
        }
        None => None,
    };
    if names
        .label_named(name, space.map(|s| s.id.as_str()))
        .is_some()
    {
        return Err(ToolError(format!("a label {name:?} already exists there")));
    }
    let mut f = Fields::new();
    f.insert("name".into(), json!(name));
    f.insert("space_id".into(), json!(space.map(|s| &s.id)));
    f.insert(
        "color".into(),
        args.get("color")
            .cloned()
            .unwrap_or_else(|| json!(crate::defaults::label_color(name))),
    );
    f.insert("id".into(), json!(w.new_id()));
    let (id, fields) = rest::prepare(f, &[("deleted", json!(false))], &["name"])?;
    rest::insert_in(w, Entity::Label, &id, fields)?;
    Ok(json!({ "name": name, "space": space.map(|s| &s.key) }))
}

/// `list_topics`: each in full, in the owner's order.
pub async fn list_projects(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let closed = match &args["closed"] {
        Value::Null => false,
        Value::Bool(b) => *b,
        _ => return Err(ToolError("closed must be true or false".into())),
    };
    let only = ctx.spaces.clone();
    let out = ctx
        .engine
        .db
        .call(move |c| {
            let names = Names::load(c, only.as_deref())?;
            let space = match args["space"].as_str() {
                Some(s) => match names.space(s) {
                    Ok(s) => Some(s.id.clone()),
                    Err(e) => return Ok(Err(e)),
                },
                None => None,
            };
            let mut topics = Vec::new();
            for p in &names.projects {
                if space.is_some() && p.space_id != space {
                    continue;
                }
                let topic = project_view(c, &p.id)?;
                if (topic["closed"] == true) == closed {
                    topics.push(topic);
                }
            }
            Ok(Ok(names.by_space(topics, "topics", space.as_deref())))
        })
        .await??;
    Ok(json!({ "spaces": out }))
}

/// `create_project`.
pub async fn create_project(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let id = in_write(ctx, move |w, names| create_project_in(w, names, &args)).await?;
    show_project(ctx, id).await
}

/// `update_project`.
pub async fn update_project(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let id = in_write(ctx, move |w, names| update_project_in(w, names, &args)).await?;
    show_project(ctx, id).await
}

/// `create_label`.
pub async fn create_label(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    in_write(ctx, move |w, names| create_label_in(w, names, &args)).await
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{flat, seed, tool, tool_error};
    use crate::testutil::TestApp;
    use serde_json::{Value, json};

    #[tokio::test]
    async fn archive_through_tools() {
        let app = TestApp::new().await;
        seed(&app).await;
        let ids = |out: &Value| -> Vec<String> {
            flat(out, "tasks")
                .iter()
                .map(|t| t["id"].as_str().unwrap_or_default().to_owned())
                .collect()
        };
        let t = tool(
            &app,
            "update_task",
            json!({"id": "00000003", "archived": true}),
        )
        .await;
        assert_eq!(t["archived"], true);
        let live = tool(&app, "list_tasks", json!({})).await;
        assert_eq!(ids(&live), ["00000001"]);
        let only = tool(&app, "list_tasks", json!({"archived": "only"})).await;
        assert_eq!(ids(&only), ["00000003"]);

        let p = tool(
            &app,
            "update_topic",
            json!({"topic": "Launch", "closed": true}),
        )
        .await;
        assert_eq!((&p["closed"], &p["status"]), (&json!(true), &json!("done")));
        let live = tool(&app, "list_tasks", json!({})).await;
        assert!(ids(&live).is_empty(), "the topic took 00000001 along");
        let context = tool(&app, "get_context", json!({})).await;
        let work = &context["spaces"][0];
        assert_eq!(work["topics"], json!([]), "{work}");
        assert_eq!(work["open_tasks"], 0);

        // Still named, to bring it back.
        let p = tool(
            &app,
            "update_topic",
            json!({"topic": "Launch", "closed": false}),
        )
        .await;
        assert_eq!(p["status"], "active");
        assert!(p.get("closed").is_none());
        let t = tool(
            &app,
            "update_task",
            json!({"id": "00000003", "archived": false}),
        )
        .await;
        assert!(t.get("archived").is_none());
        assert_eq!(ids(&tool(&app, "list_tasks", json!({})).await).len(), 2);
        let msg = tool_error(
            &app,
            "update_task",
            json!({"id": "00000003", "archived": "yes"}),
        )
        .await;
        assert!(msg.contains("true or false"), "{msg}");

        // The old name for it, and a new task in a closed one, which opens it.
        let old = json!({"topic": "Launch", "archived": true});
        assert_eq!(tool(&app, "update_topic", old).await["closed"], true);
        let more = json!({"space": "WRK", "title": "Post an update", "topic": "Launch"});
        let more = tool(&app, "create_task", more).await;
        assert_eq!(more["reopened"], json!(["Launch"]));
        assert!(more.get("archived").is_none(), "{more}");
    }

    #[tokio::test]
    async fn projects() {
        let app = TestApp::new().await;
        seed(&app).await;
        app.area("Home").await;
        let p = tool(
            &app,
            "create_topic",
            json!({"space": "PER", "name": "Move house", "status": "active", "areas": ["Home"]}),
        )
        .await;
        assert_eq!(p["name"], "Move house");
        assert_eq!(p["space"], "PER");
        assert_eq!(p["status"], "active");
        assert_eq!(p["total"], 0);
        let msg = tool_error(
            &app,
            "create_topic",
            json!({"space": "PER", "name": "move house"}),
        )
        .await;
        assert!(msg.contains("already"), "{msg}");

        let p = tool(
            &app,
            "update_topic",
            json!({"topic": "launch", "status": "done", "description": "Shipped"}),
        )
        .await;
        assert_eq!(p["status"], "done");
        assert_eq!(p["done"], 1);
        assert_eq!(p["total"], 2);
        assert!(p.get("color").is_none());

        // The list has each in full, closed ones only when asked.
        let color = json!({"topic": "Move house", "color": "teal"});
        let p = tool(&app, "update_topic", color).await;
        assert_eq!(p["color"], "teal");
        let open = tool(&app, "list_topics", json!({})).await;
        assert_eq!(flat(&open, "topics"), [p]);
        let closed = tool(&app, "list_topics", json!({"space": "WRK", "closed": true})).await;
        let closed = flat(&closed, "topics");
        assert_eq!(closed.len(), 1);
        assert_eq!(closed[0]["description"], "Shipped");
        let msg = tool_error(&app, "list_topics", json!({"space": "HOME"})).await;
        assert!(msg.contains("no space"), "{msg}");
        let new = json!({"space": "PER", "name": "Garden", "areas": ["Home"]});
        tool(&app, "create_topic", new).await;
        let first = json!({"topic": "Garden", "before": "move"});
        tool(&app, "update_topic", first).await;
        let open = flat(&tool(&app, "list_topics", json!({})).await, "topics");
        assert_eq!((&open[0]["name"], open.len()), (&json!("Garden"), 2));
        for (other, want) in [("Garden", "itself"), ("Launch", "in that space")] {
            let bad = json!({"topic": "Garden", "after": other});
            let msg = tool_error(&app, "update_topic", bad).await;
            assert!(msg.contains(want), "{msg}");
        }
        let bad = json!({"topic": "Launch", "color": "#ff0000"});
        let msg = tool_error(&app, "update_topic", bad).await;
        assert!(msg.contains("color"), "{msg}");
        let msg = tool_error(
            &app,
            "update_topic",
            json!({"topic": "Launch", "status": "over"}),
        )
        .await;
        assert!(msg.contains("status must be"), "{msg}");
    }

    #[tokio::test]
    async fn labels() {
        let app = TestApp::new().await;
        seed(&app).await;
        let l = tool(
            &app,
            "create_label",
            json!({"name": "home", "space": "PER"}),
        )
        .await;
        assert_eq!(l, json!({"name": "home", "space": "PER"}));
        let shared = tool(
            &app,
            "create_label",
            json!({"name": "waiting", "color": "#ffaa00"}),
        )
        .await;
        assert_eq!(shared["space"], json!(null));
        let msg = tool_error(
            &app,
            "create_label",
            json!({"name": "errand", "space": "WRK"}),
        )
        .await;
        assert!(msg.contains("already exists"), "{msg}");
        let msg = tool_error(&app, "create_label", json!({"name": "x", "color": "red"})).await;
        assert!(msg.contains("color"), "{msg}");
        let task = tool(
            &app,
            "create_task",
            json!({"space": "PER", "title": "Fix tap", "labels": ["home", "waiting"]}),
        )
        .await;
        assert_eq!(task["labels"], json!(["home", "waiting"]));
    }
}
