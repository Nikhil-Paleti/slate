//! Tools for a task's checklist: add items, and tick, rename or remove one.
//! Items are named by their number in the list (1 is the first) or by their
//! text, so agents never need their ids.

use rusqlite::Connection;
use serde_json::{Value, json};

use super::names::Names;
use super::tools::{Ctx, ToolError, ToolResult};
use super::write::in_write;
use crate::checklist;
use crate::engine::LocalWriter;
use crate::model::Entity;

/// Most items one call adds.
const MAX_ADD: usize = 100;

pub fn add_checklist_items_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "id": { "type": "string", "description": "The task's short id, e.g. 7k3m9x2q." },
            "items": {
                "type": "array",
                "items": { "type": "string" },
                "minItems": 1,
                "description": "Item texts, added at the end in this order."
            }
        },
        "required": ["id", "items"],
        "additionalProperties": false
    })
}

pub fn update_checklist_item_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "id": { "type": "string", "description": "The task's short id, e.g. 7k3m9x2q." },
            "item": {
                "type": ["integer", "string"],
                "description": "The item's number in the checklist (1 is the first) or its text."
            },
            "done": { "type": "boolean", "description": "Tick (true) or untick (false)." },
            "text": { "type": "string", "description": "New text." },
            "remove": { "type": "boolean", "description": "Take the item off the checklist." },
            "to": { "type": "integer", "minimum": 1, "description": "Move it to this place in the checklist; 1 is the top." }
        },
        "required": ["id", "item"],
        "additionalProperties": false
    })
}

/// A task's checklist in the agent's shape: numbered from 1.
pub fn shape(items: &[Value]) -> Value {
    items
        .iter()
        .enumerate()
        .map(|(n, i)| json!({ "n": n + 1, "text": i["text"], "done": i["done"] }))
        .collect()
}

/// The task an agent named, if it may see it: (id, short id).
fn task(
    c: &Connection,
    names: &Names,
    given: &str,
) -> rusqlite::Result<Result<(String, String), ToolError>> {
    Ok(match names.find_task(c, given)? {
        None => Err(ToolError(format!("no task {given:?}"))),
        Some(i) => {
            let id = i["id"].as_str().unwrap_or_default().to_owned();
            let key = i["short_id"].as_str().unwrap_or(&id).to_owned();
            Ok((id, key))
        }
    })
}

/// Finds one item by number or text: an exact match (ignoring case) first,
/// then the one item whose text contains the words given.
fn pick<'a>(items: &'a [Value], given: &Value) -> Result<&'a Value, ToolError> {
    let list = || {
        items
            .iter()
            .enumerate()
            .map(|(n, i)| format!("{}. {}", n + 1, i["text"].as_str().unwrap_or_default()))
            .collect::<Vec<_>>()
            .join("; ")
    };
    if items.is_empty() {
        return Err(ToolError("this task has no checklist yet".into()));
    }
    if let Some(n) = given.as_u64() {
        return usize::try_from(n)
            .ok()
            .and_then(|n| n.checked_sub(1))
            .and_then(|n| items.get(n))
            .ok_or_else(|| ToolError(format!("no item {n}; the checklist is: {}", list())));
    }
    let Some(text) = given.as_str().map(|t| t.trim().to_lowercase()) else {
        return Err(ToolError(
            "item is a number (1 is the first) or the item's text".into(),
        ));
    };
    let lower = |i: &Value| i["text"].as_str().unwrap_or_default().to_lowercase();
    if let Some(i) = items.iter().find(|i| lower(i) == text) {
        return Ok(i);
    }
    let found: Vec<&Value> = items.iter().filter(|i| lower(i).contains(&text)).collect();
    match found.as_slice() {
        [one] => Ok(one),
        [] => Err(ToolError(format!(
            "no item like {text:?}; the checklist is: {}",
            list()
        ))),
        _ => Err(ToolError(format!(
            "{text:?} fits more than one item; give its number. The checklist is: {}",
            list()
        ))),
    }
}

/// The task in full after a checklist change, as tools answer.
async fn answer(ctx: &Ctx<'_>, task: String) -> ToolResult {
    super::write::show(ctx, task).await
}

/// Item texts from a list, trimmed: none empty, at most [`MAX_ADD`].
pub fn texts(v: &Value, what: &str) -> Result<Vec<String>, ToolError> {
    let texts: Vec<String> = v
        .as_array()
        .map(|a| {
            a.iter()
                .map(|t| t.as_str().map(|t| t.trim().to_owned()).unwrap_or_default())
                .collect()
        })
        .unwrap_or_default();
    if texts.is_empty() || texts.iter().any(String::is_empty) {
        return Err(ToolError(format!(
            "{what} is a list of item texts, none empty"
        )));
    }
    if texts.len() > MAX_ADD {
        return Err(ToolError(format!("at most {MAX_ADD} items at a time")));
    }
    Ok(texts)
}

/// Adds items to the end of a task's checklist inside an open write.
pub fn add_in(w: &mut LocalWriter<'_>, task_id: &str, texts: Vec<String>) -> anyhow::Result<()> {
    for text in texts {
        let item = w.new_id();
        let position = checklist::next_position(w.tx(), task_id)?;
        w.set(Entity::CheckItem, &item, "task_id", json!(task_id))?;
        w.set(Entity::CheckItem, &item, "text", json!(text))?;
        w.set(Entity::CheckItem, &item, "done", json!(false))?;
        w.set(Entity::CheckItem, &item, "position", json!(position))?;
        w.set(Entity::CheckItem, &item, "deleted", json!(false))?;
    }
    Ok(())
}

/// The changes `done`, `text` and `remove` ask for on one item.
pub fn item_changes(args: &Value) -> Result<Vec<(&'static str, Value)>, ToolError> {
    let mut fields: Vec<(&str, Value)> = Vec::new();
    match &args["done"] {
        Value::Null => {}
        Value::Bool(b) => fields.push(("done", json!(b))),
        _ => return Err(ToolError("done must be true or false".into())),
    }
    match &args["text"] {
        Value::Null => {}
        Value::String(t) if !t.trim().is_empty() => fields.push(("text", json!(t.trim()))),
        _ => return Err(ToolError("text must be the item's new text".into())),
    }
    if args["remove"] == json!(true) {
        fields.push(("deleted", json!(true)));
    }
    if fields.is_empty() {
        return Err(ToolError(
            "nothing to change: give done, text, remove or to".into(),
        ));
    }
    Ok(fields)
}

/// The `checklist_edits` and `add_checklist` that `update_task` takes, as
/// a schema's properties.
pub fn task_edit_props() -> Value {
    json!({
        "checklist_edits": {
            "type": "array",
            "items": {
                "type": "object",
                "properties": {
                    "item": { "type": ["integer", "string"], "description": "Number (1 is the first, as the checklist stood before this call) or text." },
                    "done": { "type": "boolean" },
                    "text": { "type": "string", "description": "New text." },
                    "remove": { "type": "boolean" }
                },
                "required": ["item"],
                "additionalProperties": false
            },
            "description": "Tick, untick, rename or remove checklist items. Numbers are as the checklist stood before this call, so removing one doesn't shift the rest."
        },
        "add_checklist": { "type": "array", "items": { "type": "string" }, "description": "Items to add to the end of the checklist, after the edits." }
    })
}

/// Applies `checklist_edits`, then `add_checklist`, to a task inside an open
/// write. Every edit finds its item in the checklist as it was before any of
/// them. Whether anything was asked for.
pub fn task_edits_in(
    w: &mut LocalWriter<'_>,
    task_id: &str,
    args: &Value,
) -> Result<bool, ToolError> {
    let edits = match &args["checklist_edits"] {
        Value::Null => vec![],
        Value::Array(a) => a.clone(),
        _ => return Err(ToolError("checklist_edits must be a list".into())),
    };
    let adds = match &args["add_checklist"] {
        Value::Null => vec![],
        Value::Array(a) if a.is_empty() => vec![],
        v => texts(v, "add_checklist")?,
    };
    let items = checklist::items(w.tx(), task_id)?;
    let mut planned = Vec::with_capacity(edits.len());
    for edit in &edits {
        let fields = item_changes(edit)?;
        let id = pick(&items, &edit["item"])?["id"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        planned.push((id, fields));
    }
    for (id, fields) in planned {
        for (field, value) in fields {
            w.set(Entity::CheckItem, &id, field, value)?;
        }
    }
    let any = !edits.is_empty() || !adds.is_empty();
    add_in(w, task_id, adds)?;
    Ok(any)
}

/// `add_checklist_items` inside an open write: the task's (id, short id).
pub fn add_checklist_items_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<(String, String), ToolError> {
    let texts = texts(&args["items"], "items")?;
    let (id, key) = task(w.tx(), names, args["id"].as_str().unwrap_or_default())??;
    add_in(w, &id, texts)?;
    Ok((id, key))
}

/// `update_checklist_item` inside an open write: the task's (id, short id).
pub fn update_checklist_item_in(
    w: &mut LocalWriter<'_>,
    names: &Names,
    args: &Value,
) -> Result<(String, String), ToolError> {
    let to = match &args["to"] {
        Value::Null => None,
        v => Some(
            v.as_u64()
                .filter(|n| *n > 0)
                .and_then(|n| usize::try_from(n).ok())
                .ok_or_else(|| ToolError("to is a place in the checklist; 1 is the top".into()))?,
        ),
    };
    let more = ["done", "text", "remove"]
        .iter()
        .any(|k| !args[*k].is_null());
    let fields = match to {
        Some(_) if !more => Vec::new(),
        _ => item_changes(args)?,
    };
    let (id, key) = task(w.tx(), names, args["id"].as_str().unwrap_or_default())??;
    let items = checklist::items(w.tx(), &id)?;
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let item = text(&pick(&items, &args["item"])?["id"]);
    for (field, value) in fields {
        w.set(Entity::CheckItem, &item, field, value)?;
    }
    if let Some(to) = to {
        let now: Vec<(String, String)> = items
            .iter()
            .map(|i| (text(&i["id"]), text(&i["position"])))
            .collect();
        for (id, position) in crate::order::place_at(&now, &item, to - 1) {
            w.set(Entity::CheckItem, &id, "position", json!(position))?;
        }
    }
    Ok((id, key))
}

/// `add_checklist_items`.
pub async fn add_checklist_items(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let (id, _) = in_write(ctx, move |w, names| add_checklist_items_in(w, names, &args)).await?;
    answer(ctx, id).await
}

/// `update_checklist_item`.
pub async fn update_checklist_item(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let (id, _) = in_write(ctx, move |w, names| {
        update_checklist_item_in(w, names, &args)
    })
    .await?;
    answer(ctx, id).await
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{seed, tool, tool_error};
    use crate::testutil::TestApp;
    use serde_json::json;

    #[tokio::test]
    async fn add_tick_rename_remove() {
        let app = TestApp::new().await;
        seed(&app).await;
        let out = tool(
            &app,
            "add_checklist_items",
            json!({"id": "00000003", "items": ["Eggs", " Oat milk ", "Bread"]}),
        )
        .await;
        assert_eq!(out["id"], "00000003");
        assert_eq!(
            out["checklist"][1],
            json!({"n": 2, "text": "Oat milk", "done": false})
        );

        let out = tool(
            &app,
            "update_checklist_item",
            json!({"id": "00000003", "item": "milk", "done": true}),
        )
        .await;
        assert_eq!(out["checklist"][1]["done"], true);
        let out = tool(
            &app,
            "update_checklist_item",
            json!({"id": "00000003", "item": 3, "text": "Sourdough"}),
        )
        .await;
        assert_eq!(out["checklist"][2]["text"], "Sourdough");
        let out = tool(
            &app,
            "update_checklist_item",
            json!({"id": "00000003", "item": "EGGS", "remove": true}),
        )
        .await;
        assert_eq!(out["checklist"].as_array().unwrap().len(), 2);
        assert_eq!(out["checklist"][0]["n"], 1);

        let task = tool(&app, "get_task", json!({"id": "00000003"})).await;
        assert_eq!(task["checklist"][0]["text"], "Oat milk");
        let list = tool(&app, "list_tasks", json!({"space": "PER"})).await;
        assert_eq!(
            list["spaces"][0]["tasks"][0]["checklist"],
            json!({"total": 2, "done": 1})
        );
        let plain = tool(&app, "get_task", json!({"id": "00000001"})).await;
        assert!(plain.get("checklist").is_none());
    }

    #[tokio::test]
    async fn explains_what_it_cant_find() {
        let app = TestApp::new().await;
        seed(&app).await;
        let msg = tool_error(
            &app,
            "update_checklist_item",
            json!({"id": "00000003", "item": 1, "done": true}),
        )
        .await;
        assert!(msg.contains("no checklist"), "{msg}");
        tool(
            &app,
            "add_checklist_items",
            json!({"id": "00000003", "items": ["Eggs", "Egg cups"]}),
        )
        .await;
        let msg = tool_error(
            &app,
            "update_checklist_item",
            json!({"id": "00000003", "item": "egg", "done": true}),
        )
        .await;
        assert!(msg.contains("more than one"), "{msg}");
        let msg = tool_error(
            &app,
            "update_checklist_item",
            json!({"id": "00000003", "item": 9, "done": true}),
        )
        .await;
        assert!(msg.contains("1. Eggs; 2. Egg cups"), "{msg}");
        let msg = tool_error(
            &app,
            "update_checklist_item",
            json!({"id": "00000003", "item": 1}),
        )
        .await;
        assert!(msg.contains("nothing to change"), "{msg}");
        let msg = tool_error(
            &app,
            "add_checklist_items",
            json!({"id": "PER-9", "items": ["x"]}),
        )
        .await;
        assert!(msg.contains("no task"), "{msg}");
        let msg = tool_error(
            &app,
            "add_checklist_items",
            json!({"id": "00000003", "items": [" "]}),
        )
        .await;
        assert!(msg.contains("none empty"), "{msg}");
    }

    #[tokio::test]
    async fn moves_an_item() {
        let app = TestApp::new().await;
        seed(&app).await;
        tool(
            &app,
            "add_checklist_items",
            json!({"id": "00000003", "items": ["Eggs", "Milk", "Bread"]}),
        )
        .await;
        let texts = |out: &serde_json::Value| -> Vec<String> {
            let list = out["checklist"].as_array().unwrap();
            let text = |i: &serde_json::Value| i["text"].as_str().unwrap().to_owned();
            list.iter().map(text).collect()
        };
        let move_to = |item: &str, to: u32| json!({"id": "00000003", "item": item, "to": to});
        let out = tool(&app, "update_checklist_item", move_to("bread", 1)).await;
        assert_eq!(texts(&out), ["Bread", "Eggs", "Milk"]);
        let out = tool(&app, "update_checklist_item", move_to("bread", 9)).await;
        assert_eq!(texts(&out), ["Eggs", "Milk", "Bread"]);
        let out = tool(
            &app,
            "update_checklist_item",
            json!({"id": "00000003", "item": "milk", "to": 1, "done": true}),
        )
        .await;
        assert_eq!(texts(&out), ["Milk", "Eggs", "Bread"]);
        assert_eq!(out["checklist"][0]["done"], true);
        let msg = tool_error(&app, "update_checklist_item", move_to("milk", 0)).await;
        assert!(msg.contains("1 is the top"), "{msg}");
    }
}
