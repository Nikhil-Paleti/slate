//! Tools for topics and labels.

use serde_json::{Value, json};

use super::names::Names;
use super::tools::{Ctx, ToolError, ToolResult};
use super::write::in_write;
use crate::engine::LocalWriter;
use crate::model::{Entity, HABIT_COLORS};
use crate::rest::{self, Fields};

const TOPIC_STATUS: [&str; 5] = ["planned", "active", "paused", "done", "canceled"];

pub fn list_topics_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "space": { "type": "string", "description": "A space's name, for the topics in it." },
            "closed": { "type": "boolean", "description": "true lists only the closed ones, false (the default) only those that aren't." }
        },
        "additionalProperties": false
    })
}

/// The schema of a topic's `color`.
fn color_schema() -> Value {
    json!({ "type": "string", "enum": HABIT_COLORS, "description": "Its own color, which the app takes on while the topic is open. \"\" for its main space's." })
}

pub fn create_topic_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "name": { "type": "string" },
            "description": { "type": "string", "description": "Markdown." },
            "status": { "type": "string", "enum": TOPIC_STATUS, "description": "Default planned." },
            "color": color_schema(),
            "spaces": super::spaces::spaces_schema("the spaces the topic goes in, one or more. Its color comes from the main one, and its time counts there.")
        },
        "required": ["name", "spaces"],
        "additionalProperties": false
    })
}

pub fn update_topic_schema() -> Value {
    let mut schema = json!({
        "type": "object",
        "properties": {
            "topic": { "type": "string", "description": "The topic's name or id." },
            "name": { "type": "string", "description": "A new name." },
            "description": { "type": "string", "description": "Markdown." },
            "status": { "type": "string", "enum": TOPIC_STATUS },
            "color": color_schema(),
            "spaces": super::spaces::spaces_schema("every space the topic is in, replacing the ones before. It needs at least one."),
            "add_spaces": { "type": "array", "items": { "type": "string" }, "description": "Space names to put it in as well, keeping the others." },
            "remove_spaces": { "type": "array", "items": { "type": "string" }, "description": "Space names to take it out of." },
            "closed": { "type": "boolean", "description": "true closes it, for a topic that's finished: its status becomes done and it leaves lists and get_context with everything in it, which stays as it is, searchable and counted. false reopens it as active, with its main space if every one it's in is closed." }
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
            "color": { "type": "string", "description": "#rrggbb. Leave it out for the colour the app would pick for the name." }
        },
        "required": ["name"],
        "additionalProperties": false
    })
}

pub fn update_label_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "label": { "type": "string", "description": "The label's name or id." },
            "name": { "type": "string", "description": "Its new name. Not one another label has." }
        },
        "required": ["label", "name"],
        "additionalProperties": false
    })
}

/// The text fields an agent may set on a topic.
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

/// A topic as agents see it, with its progress.
pub fn topic_view(c: &rusqlite::Connection, id: &str) -> rusqlite::Result<Value> {
    c.query_row(
        &format!(
            "SELECT p.name, p.status, p.description,
                    (SELECT json_group_array(n.name ORDER BY a.key) FROM json_each({spaces}) a
                     JOIN spaces n ON n.id = a.value),
                    count(i.id) FILTER (WHERE i.status = 'done'),
                    count(i.id) FILTER (WHERE i.status != 'canceled'), {archived}, p.color
             FROM topics p LEFT JOIN tasks i ON i.topic_id = p.id AND i.deleted = 0 AND i.status IS NOT NULL
             WHERE p.id = ?1 GROUP BY p.id",
            spaces = crate::space_items::topic_all("p"),
            archived = crate::archive::topic_sql("p")
        ),
        [id],
        |r| {
            let mut v = json!({
                "id": id,
                "name": r.get::<_, String>(0)?,
                "status": r.get::<_, String>(1)?,
                "description": r.get::<_, String>(2)?,
                "spaces": serde_json::from_str::<Value>(&r.get::<_, String>(3)?).unwrap_or_default(),
                "done": r.get::<_, i64>(4)?,
                "total": r.get::<_, i64>(5)?,
            });
            let color: String = r.get(7)?;
            if !color.is_empty() {
                v["color"] = json!(color);
            }
            if r.get::<_, bool>(6)? || matches!(v["status"].as_str(), Some("done" | "canceled")) {
                v["closed"] = json!(true);
            }
            Ok(v)
        },
    )
}

async fn show_topic(ctx: &Ctx<'_>, id: String) -> ToolResult {
    Ok(ctx.engine.db.call(move |c| Ok(topic_view(c, &id)?)).await?)
}

/// `create_topic` inside an open write: the new topic's id.
pub fn create_topic_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<String, ToolError> {
    let mut f = text_fields(args)?;
    if !f.contains_key("name") {
        return Err(ToolError("name is required".into()));
    }
    if names.has_topic(f["name"].as_str().unwrap_or_default()) {
        return Err(ToolError("there's a topic with this name already".into()));
    }
    let spaces = super::spaces::space_ids(names, &args["spaces"], "spaces")?;
    f.insert("spaces".into(), json!(spaces));
    let defaults = [
        ("description", json!("")),
        ("color", json!("")),
        ("status", json!(crate::defaults::TOPIC_STATUS)),
        ("position", json!("")),
        ("deleted", json!(false)),
    ];
    f.insert("id".into(), json!(w.new_id()));
    let (id, fields) = rest::prepare(f, &defaults, &["name"])?;
    rest::insert_in(w, Entity::Topic, &id, fields)?;
    Ok(id)
}

/// `update_topic` inside an open write: the topic's id.
pub fn update_topic_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<String, ToolError> {
    let id = names
        .topic(args["topic"].as_str().unwrap_or_default())?
        .id
        .clone();
    let mut f = text_fields(args)?;
    if let Some(spaces) = args.get("spaces") {
        let ids = super::spaces::space_ids(names, spaces, "spaces")?;
        f.insert("spaces".into(), json!(ids));
    }
    let now = rest::topics::read(w.tx(), &id)?.map_or(Value::Null, |p| p["spaces"].clone());
    super::spaces::add_and_remove(names, args, &now, &mut f)?;
    if let Some(closed) = args.get("closed") {
        f.insert("closed".into(), closed.clone());
    }
    if f.is_empty() && !super::order::asked(args) {
        return Err(ToolError("nothing to change".into()));
    }
    if !f.is_empty() {
        rest::update_in(w, Entity::Topic, &id, f)?;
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
    if names.label_named(name).is_some() {
        return Err(ToolError(format!("a label {name:?} already exists")));
    }
    let mut f = Fields::new();
    f.insert("name".into(), json!(name));
    f.insert(
        "color".into(),
        args.get("color")
            .cloned()
            .unwrap_or_else(|| json!(crate::defaults::label_color(name))),
    );
    f.insert("id".into(), json!(w.new_id()));
    let (id, fields) = rest::prepare(f, &[("deleted", json!(false))], &["name"])?;
    rest::insert_in(w, Entity::Label, &id, fields)?;
    Ok(json!({ "name": name }))
}

/// `update_label` inside an open write: the label as agents see it.
pub fn update_label_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<Value, ToolError> {
    let id = &names.label(args["label"].as_str().unwrap_or_default())?.id;
    let name = args["name"].as_str().map(str::trim).unwrap_or_default();
    if name.is_empty() {
        return Err(ToolError("name can't be empty".into()));
    }
    if names.label_named(name).is_some_and(|l| l.id != *id) {
        return Err(ToolError(format!("a label {name:?} already exists")));
    }
    let mut f = Fields::new();
    f.insert("name".into(), json!(name));
    rest::update_in(w, Entity::Label, id, f)?;
    Ok(json!({ "name": name }))
}

/// `list_topics`: each in full, in the owner's order.
pub async fn list_topics(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let closed = match &args["closed"] {
        Value::Null => false,
        Value::Bool(b) => *b,
        _ => return Err(ToolError("closed must be true or false".into())),
    };
    let out = ctx
        .engine
        .db
        .call(move |c| {
            let names = Names::load(c)?;
            let space = match args["space"].as_str() {
                Some(a) => Some(names.space(a)?.name.clone()),
                None => None,
            };
            let mut topics = Vec::new();
            for p in &names.topics {
                let topic = topic_view(c, &p.id)?;
                let within = space.as_ref().is_none_or(|a| {
                    topic["spaces"]
                        .as_array()
                        .is_some_and(|l| l.contains(&json!(a)))
                });
                if within && (topic["closed"] == true) == closed {
                    topics.push(topic);
                }
            }
            Ok(topics)
        })
        .await?;
    Ok(json!({ "topics": out }))
}

/// `create_topic`.
pub async fn create_topic(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let id = in_write(ctx, move |w, names| create_topic_in(w, names, &args)).await?;
    show_topic(ctx, id).await
}

/// `update_topic`.
pub async fn update_topic(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let id = in_write(ctx, move |w, names| update_topic_in(w, names, &args)).await?;
    show_topic(ctx, id).await
}

/// `create_label`.
pub async fn create_label(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    in_write(ctx, move |w, names| create_label_in(w, names, &args)).await
}

/// `update_label`.
pub async fn update_label(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    in_write(ctx, move |w, names| update_label_in(w, names, &args)).await
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{items, seed, tool, tool_error};
    use crate::testutil::TestApp;
    use serde_json::{Value, json};

    #[tokio::test]
    async fn archive_through_tools() {
        let app = TestApp::new().await;
        seed(&app).await;
        let ids = |out: &Value| -> Vec<String> {
            items(out, "tasks")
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
        assert_eq!(context["topics"], json!([]), "{context}");
        assert_eq!(context["open_tasks"], 0);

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
        let more = json!({"title": "Post an update", "topic": "Launch"});
        let more = tool(&app, "create_task", more).await;
        assert_eq!(more["reopened"], json!(["Launch"]));
        assert!(more.get("archived").is_none(), "{more}");
    }

    #[tokio::test]
    async fn topics() {
        let app = TestApp::new().await;
        seed(&app).await;
        app.space("Home").await;
        let p = tool(
            &app,
            "create_topic",
            json!({"name": "Move house", "status": "active", "spaces": ["Home"]}),
        )
        .await;
        assert_eq!(p["name"], "Move house");
        assert_eq!(p["spaces"], json!(["Home"]));
        assert_eq!(p["status"], "active");
        assert_eq!(p["total"], 0);
        let msg = tool_error(&app, "create_topic", json!({"name": "move house"})).await;
        assert!(msg.contains("already"), "{msg}");

        let p = tool(
            &app,
            "update_topic",
            json!({"topic": "launch", "status": "done", "description": "Shipped"}),
        )
        .await;
        assert_eq!(p["status"], "done");
        assert_eq!((&p["done"], &p["total"]), (&json!(1), &json!(2)));
        assert!(p.get("color").is_none());

        // The list has each in full, closed ones only when asked.
        let color = json!({"topic": "Move house", "color": "teal"});
        let p = tool(&app, "update_topic", color).await;
        assert_eq!(p["color"], "teal");
        let open = tool(&app, "list_topics", json!({})).await;
        assert_eq!(items(&open, "topics"), [p]);
        let closed = tool(&app, "list_topics", json!({"closed": true})).await;
        let closed = items(&closed, "topics");
        assert_eq!(closed.len(), 1);
        assert_eq!(closed[0]["description"], "Shipped");
        let msg = tool_error(&app, "list_topics", json!({"space": "Garage"})).await;
        assert!(msg.contains("no space"), "{msg}");
        let home = tool(&app, "list_topics", json!({"space": "home"})).await;
        assert_eq!(home["topics"].as_array().unwrap().len(), 1);
        let work = tool(&app, "list_topics", json!({"space": "Work"})).await;
        assert_eq!(work["topics"], json!([]), "Launch is done");
        let new = json!({"name": "Garden", "spaces": ["Home"]});
        tool(&app, "create_topic", new).await;
        let first = json!({"topic": "Garden", "before": "move"});
        tool(&app, "update_topic", first).await;
        let open = items(&tool(&app, "list_topics", json!({})).await, "topics");
        assert_eq!((&open[0]["name"], open.len()), (&json!("Garden"), 2));
        let bad = json!({"topic": "Garden", "after": "Garden"});
        let msg = tool_error(&app, "update_topic", bad).await;
        assert!(msg.contains("itself"), "{msg}");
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
        let l = tool(&app, "create_label", json!({"name": "home"})).await;
        assert_eq!(l, json!({"name": "home"}));
        tool(
            &app,
            "create_label",
            json!({"name": "waiting", "color": "#ffaa00"}),
        )
        .await;
        let msg = tool_error(&app, "create_label", json!({"name": "errand"})).await;
        assert!(msg.contains("already exists"), "{msg}");
        let msg = tool_error(&app, "create_label", json!({"name": "x", "color": "red"})).await;
        assert!(msg.contains("color"), "{msg}");
        let task = tool(
            &app,
            "create_task",
            json!({"title": "Fix tap", "labels": ["home", "waiting"]}),
        )
        .await;
        assert_eq!(task["labels"], json!(["home", "waiting"]));
    }
}
