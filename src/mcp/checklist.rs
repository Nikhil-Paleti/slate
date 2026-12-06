//! Tools for an issue's checklist: add items, and tick, rename or remove one.
//! Items are named by their number in the list (1 is the first) or by their
//! text, so agents never need their ids.

use rusqlite::Connection;
use serde_json::{Value, json};

use super::names::Names;
use super::tools::{Ctx, ToolError, ToolResult};
use crate::checklist;
use crate::model::Entity;

/// Most items one call adds.
const MAX_ADD: usize = 100;

pub fn add_checklist_items_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "id": { "type": "string", "description": "The issue's short id, e.g. PER-12." },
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
            "id": { "type": "string", "description": "The issue's short id, e.g. PER-12." },
            "item": {
                "type": ["integer", "string"],
                "description": "The item's number in the checklist (1 is the first) or its text."
            },
            "done": { "type": "boolean", "description": "Tick (true) or untick (false)." },
            "text": { "type": "string", "description": "New text." },
            "remove": { "type": "boolean", "description": "Take the item off the checklist." }
        },
        "required": ["id", "item"],
        "additionalProperties": false
    })
}

/// An issue's checklist in the agent's shape: numbered from 1.
pub fn shape(items: &[Value]) -> Value {
    items
        .iter()
        .enumerate()
        .map(|(n, i)| json!({ "n": n + 1, "text": i["text"], "done": i["done"] }))
        .collect()
}

/// The issue an agent named, if it may see it: (id, short id).
fn issue(
    c: &Connection,
    names: &Names,
    given: &str,
) -> rusqlite::Result<Result<(String, String), ToolError>> {
    Ok(match names.find_issue(c, given)? {
        None => Err(ToolError(format!("no issue {given:?}"))),
        Some(i) => {
            let id = i["id"].as_str().unwrap_or_default().to_owned();
            let key = i["identifier"].as_str().unwrap_or(&id).to_owned();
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
        return Err(ToolError("this issue has no checklist yet".into()));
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

/// The checklist after a change, as tools answer.
async fn answer(ctx: &Ctx<'_>, issue: String, key: String) -> ToolResult {
    let items = ctx
        .engine
        .db
        .call(move |c| Ok(checklist::items(c, &issue)?))
        .await?;
    Ok(json!({ "id": key, "checklist": shape(&items) }))
}

/// `add_checklist_items`.
pub async fn add_checklist_items(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let given = args["id"].as_str().unwrap_or_default().to_owned();
    let texts: Vec<String> = args["items"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(|t| t.trim().to_owned())
                .collect()
        })
        .unwrap_or_default();
    if texts.is_empty() || texts.iter().any(String::is_empty) {
        return Err(ToolError(
            "items is a list of item texts, none empty".into(),
        ));
    }
    if texts.len() > MAX_ADD {
        return Err(ToolError(format!("at most {MAX_ADD} items at a time")));
    }
    let only = ctx.spaces.clone();
    let (id, key) = ctx
        .engine
        .db
        .call(move |c| {
            let names = Names::load(c, only.as_deref())?;
            Ok(issue(c, &names, &given)?)
        })
        .await??;
    let issue_id = id.clone();
    ctx.engine
        .write(ctx.caller.author(), move |w| {
            for text in texts {
                let item = uuid::Uuid::now_v7().to_string();
                let position = checklist::next_position(w.tx(), &issue_id)?;
                w.set(Entity::CheckItem, &item, "issue_id", json!(issue_id))?;
                w.set(Entity::CheckItem, &item, "text", json!(text))?;
                w.set(Entity::CheckItem, &item, "done", json!(false))?;
                w.set(Entity::CheckItem, &item, "position", json!(position))?;
                w.set(Entity::CheckItem, &item, "deleted", json!(false))?;
            }
            Ok(())
        })
        .await?;
    answer(ctx, id, key).await
}

/// `update_checklist_item`.
pub async fn update_checklist_item(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let given = args["id"].as_str().unwrap_or_default().to_owned();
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
            "nothing to change: give done, text or remove".into(),
        ));
    }
    let only = ctx.spaces.clone();
    let wanted = args["item"].clone();
    let (id, key, item) = ctx
        .engine
        .db
        .call(move |c| {
            let names = Names::load(c, only.as_deref())?;
            let (id, key) = match issue(c, &names, &given)? {
                Ok(found) => found,
                Err(e) => return Ok(Err(e)),
            };
            let items = checklist::items(c, &id)?;
            Ok(pick(&items, &wanted).map(|i| {
                let item = i["id"].as_str().unwrap_or_default().to_owned();
                (id, key, item)
            }))
        })
        .await??;
    ctx.engine
        .write(ctx.caller.author(), move |w| {
            for (field, value) in fields {
                w.set(Entity::CheckItem, &item, field, value)?;
            }
            Ok(())
        })
        .await?;
    answer(ctx, id, key).await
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
            json!({"id": "per-1", "items": ["Eggs", " Oat milk ", "Bread"]}),
        )
        .await;
        assert_eq!(out["id"], "PER-1");
        assert_eq!(
            out["checklist"][1],
            json!({"n": 2, "text": "Oat milk", "done": false})
        );

        let out = tool(
            &app,
            "update_checklist_item",
            json!({"id": "PER-1", "item": "milk", "done": true}),
        )
        .await;
        assert_eq!(out["checklist"][1]["done"], true);
        let out = tool(
            &app,
            "update_checklist_item",
            json!({"id": "PER-1", "item": 3, "text": "Sourdough"}),
        )
        .await;
        assert_eq!(out["checklist"][2]["text"], "Sourdough");
        let out = tool(
            &app,
            "update_checklist_item",
            json!({"id": "PER-1", "item": "EGGS", "remove": true}),
        )
        .await;
        assert_eq!(out["checklist"].as_array().unwrap().len(), 2);
        assert_eq!(out["checklist"][0]["n"], 1);

        let issue = tool(&app, "get_issue", json!({"id": "PER-1"})).await;
        assert_eq!(issue["checklist"][0]["text"], "Oat milk");
        let list = tool(&app, "list_issues", json!({"space": "PER"})).await;
        assert_eq!(
            list["issues"][0]["checklist"],
            json!({"total": 2, "done": 1})
        );
        let plain = tool(&app, "get_issue", json!({"id": "WRK-1"})).await;
        assert!(plain.get("checklist").is_none());
    }

    #[tokio::test]
    async fn explains_what_it_cant_find() {
        let app = TestApp::new().await;
        seed(&app).await;
        let msg = tool_error(
            &app,
            "update_checklist_item",
            json!({"id": "PER-1", "item": 1, "done": true}),
        )
        .await;
        assert!(msg.contains("no checklist"), "{msg}");
        tool(
            &app,
            "add_checklist_items",
            json!({"id": "PER-1", "items": ["Eggs", "Egg cups"]}),
        )
        .await;
        let msg = tool_error(
            &app,
            "update_checklist_item",
            json!({"id": "PER-1", "item": "egg", "done": true}),
        )
        .await;
        assert!(msg.contains("more than one"), "{msg}");
        let msg = tool_error(
            &app,
            "update_checklist_item",
            json!({"id": "PER-1", "item": 9, "done": true}),
        )
        .await;
        assert!(msg.contains("1. Eggs; 2. Egg cups"), "{msg}");
        let msg = tool_error(
            &app,
            "update_checklist_item",
            json!({"id": "PER-1", "item": 1}),
        )
        .await;
        assert!(msg.contains("nothing to change"), "{msg}");
        let msg = tool_error(
            &app,
            "add_checklist_items",
            json!({"id": "PER-9", "items": ["x"]}),
        )
        .await;
        assert!(msg.contains("no issue"), "{msg}");
        let msg = tool_error(
            &app,
            "add_checklist_items",
            json!({"id": "PER-1", "items": [" "]}),
        )
        .await;
        assert!(msg.contains("none empty"), "{msg}");
    }
}
