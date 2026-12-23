//! `search` and `review`: finding past work, archived or not, and looking
//! back over a period.

use serde_json::{Value, json};

use super::names::Names;
use super::tools::{Ctx, ToolError, ToolResult};
use crate::rest::search::SearchQuery;

pub fn search_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "query": { "type": "string", "description": "Words that must all match in a title, description, checklist item or time note; the start of a word counts, and \"quoted words\" match as a phrase." },
            "topic": { "type": "string", "description": "Topic name or id: its tasks and notes, and the topic itself." },
            "space": { "type": "string", "description": "Space name or id: its work, its own or its topics'." },
            "kind": { "type": "string", "enum": ["task", "note", "topic"], "description": "Only these. Default: all three." },
            "status": { "type": "array", "items": { "type": "string" }, "description": "Only these statuses, like [\"done\"]." },
            "from": { "type": "string", "description": "YYYY-MM-DD: only work closed (or made, if still open) on or after this day." },
            "to": { "type": "string", "description": "YYYY-MM-DD: only work closed (or made, if still open) on or before this day." },
            "archived": { "type": "string", "enum": ["include", "only", "exclude"], "description": "include (default) finds archived work too, listed after live work; only finds just archived work; exclude leaves it out." },
            "limit": { "type": "integer", "minimum": 1, "maximum": 200, "description": "Default 20." }
        },
        "required": ["query"],
        "additionalProperties": false
    })
}

pub fn review_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "from": { "type": "string", "description": "First day, YYYY-MM-DD, like 2026-01-01 for a year. Default: the 7 days up to `to`." },
            "to": { "type": "string", "description": "Last day, YYYY-MM-DD, included. Default today." },
            "before": { "type": "string", "description": "First day of the stretch to compare with, as long as this one: 2025-01-01 for last year. Default: the days right before." }
        },
        "additionalProperties": false
    })
}

/// `search`.
pub async fn search(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let arg = |k: &str| {
        args[k]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let status = match &args["status"] {
        Value::Null => None,
        Value::Array(a) => Some(
            a.iter()
                .map(|s| s.as_str().map(str::to_owned))
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| ToolError("status must be a list of statuses".into()))?
                .join(","),
        ),
        _ => return Err(ToolError("status must be a list of statuses".into())),
    };
    let params = SearchQuery {
        q: arg("query"),
        kind: arg("kind").map(|k| match k.as_str() {
            "topic" => "topic".to_owned(),
            _ => k,
        }),
        status,
        from: arg("from"),
        to: arg("to"),
        archived: arg("archived"),
        limit: Some(args["limit"].as_i64().unwrap_or(20).clamp(1, 200)),
        ..Default::default()
    };
    let (topic, space) = (arg("topic"), arg("space"));
    let mut q = crate::rest::search::query(params)?;
    let only = ctx.spaces.clone();
    ctx.engine
        .db
        .call(move |c| {
            let names = Names::load(c, only.as_deref())?;
            q.only = names.only();
            let resolved = (|| -> Result<(), ToolError> {
                if let Some(p) = &topic {
                    q.topic = Some(names.topic(p)?.id.clone());
                }
                if let Some(i) = &space {
                    q.space = Some(names.space(i)?.id.clone());
                }
                Ok(())
            })();
            if let Err(e) = resolved {
                return Ok(Err(e));
            }
            let mut found = match crate::search::run(c, &q) {
                Ok(found) => found,
                Err(e) => return Ok(Err(ToolError(e))),
            };
            for r in found.iter_mut().filter(|r| r["kind"] != "topic") {
                names.count_seen(c, &mut r["task"])?;
            }
            let results: Vec<Value> = found
                .iter()
                .map(|r| {
                    let mut out = if r["kind"] == "topic" {
                        let p = &r["topic"];
                        let mut v = json!({
                            "kind": "topic",
                            "name": p["name"],
                            "spaces": names.space_names(&p["spaces"]),
                            "status": p["status"],
                        });
                        if p["archived"] == true {
                            v["archived"] = json!(true);
                        }
                        v
                    } else {
                        names.task(&r["task"], None, false)
                    };
                    out["matched"] = r["matched"].clone();
                    if r["matched"]
                        .as_array()
                        .is_some_and(|m| m.iter().any(|f| f != "title" && f != "name"))
                    {
                        out["snippet"] = r["snippet"].clone();
                    }
                    out
                })
                .collect();
            Ok(Ok(json!({ "results": results })))
        })
        .await?
}

/// Days a review covers when its first isn't given.
const REVIEW_DAYS: i64 = 7;

/// How many slipped tasks a review names, the longest first.
const MOST_SLIPPED: usize = 10;

/// `review`: the numbers the Review page shows.
pub async fn review(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let day = |k: &str| args[k].as_str().filter(|s| !s.trim().is_empty());
    let from = match (day("from"), day("to")) {
        (Some(from), _) => from.to_owned(),
        (None, to) => {
            let to = match to {
                Some(to) => crate::habits::parse_date(to)
                    .ok_or_else(|| ToolError("to must be YYYY-MM-DD".into()))?,
                None => crate::habits::server_today(),
            };
            slate_core::dates::add(to, 1 - REVIEW_DAYS).to_string()
        }
    };
    let (days, before) = crate::rest::review::period(Some(&from), day("to"), day("before"))?;
    let only = ctx.spaces.clone();
    ctx.engine
        .db
        .call(move |c| {
            let names = Names::load(c, only.as_deref())?;
            let today = crate::habits::server_today();
            let mut out = crate::review::review(c, &days, &before, today, names.only().as_deref())?;
            name_tasks(&mut out);
            busy_hours_only(&mut out["hours"]);
            if let Some(slipped) = out["slipped"].as_array_mut() {
                let more = slipped.len().saturating_sub(MOST_SLIPPED);
                slipped.truncate(MOST_SLIPPED);
                if more > 0 {
                    out["slipped_more"] = more.into();
                }
            }
            Ok(out)
        })
        .await
        .map_err(Into::into)
}

/// Names each task by its short id alone, as the other tools do.
fn name_tasks(v: &mut Value) {
    match v {
        Value::Array(list) => list.iter_mut().for_each(name_tasks),
        Value::Object(o) => {
            if let Some(id) = o.remove("short_id") {
                if id.is_string() {
                    o.insert("id".into(), id);
                }
                if o.get("old_id").is_some_and(Value::is_null) {
                    o.remove("old_id");
                }
            }
            o.values_mut().for_each(name_tasks);
        }
        _ => {}
    }
}

/// Each row's hours by the clock, with only those that had something in
/// them: `{"21": {"updated": 3}}`.
fn busy_hours_only(hours: &mut Value) {
    let first = hours["first_hour"].as_u64().unwrap_or(0);
    let Some(rows) = hours["rows"].as_array_mut() else {
        return;
    };
    for row in rows {
        for who in ["you", "agents"] {
            let mut busy = serde_json::Map::new();
            for (kind, counts) in row[who].take().as_object().into_iter().flatten() {
                for (n, count) in (0..).zip(counts.as_array().into_iter().flatten()) {
                    if count != 0 {
                        let hour = busy.entry(((first + n) % 24).to_string());
                        hour.or_insert_with(|| json!({}))[kind] = count.clone();
                    }
                }
            }
            row[who] = busy.into();
        }
    }
    if let Some(hours) = hours.as_object_mut() {
        hours.remove("first_hour");
    }
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{seed, tool, tool_error};
    use crate::testutil::TestApp;
    use serde_json::json;

    #[tokio::test]
    async fn finds_past_work_and_reviews_a_period() {
        let app = TestApp::new().await;
        seed(&app).await;
        tool(
            &app,
            "update_task",
            json!({"id": "00000002", "archived": true, "description": "Posted on the blog"}),
        )
        .await;

        let out = tool(&app, "search", json!({"query": "launch"})).await;
        let results = out["results"].as_array().unwrap();
        assert_eq!(results.len(), 2, "{out}");
        assert_eq!(results[0]["kind"], "topic");
        assert_eq!(results[1]["id"], "00000002");
        assert_eq!(results[1]["archived"], true, "archived, and last");

        let out = tool(&app, "search", json!({"query": "blog"})).await;
        assert_eq!(out["results"][0]["snippet"], "Posted on the **blog**");
        let out = tool(
            &app,
            "search",
            json!({"query": "launch", "archived": "exclude"}),
        )
        .await;
        assert_eq!(out["results"].as_array().unwrap().len(), 1);
        let msg = tool_error(&app, "search", json!({"query": "  "})).await;
        assert!(msg.contains("word"), "{msg}");

        let today = crate::habits::server_today().to_string();
        let r = tool(&app, "review", json!({"from": today})).await;
        assert_eq!(r["done"], 1, "{r}");
        assert_eq!(r["spaces"][0]["topics"][0]["done"][0]["id"], "00000002");
        let hour = r["hours"]["rows"][0]["you"].as_object().unwrap();
        assert!(hour.values().any(|h| h["finished"] == 1), "{r}");
        assert_eq!(r["spaces"][0]["topics"][0]["topic"]["name"], "Launch");
    }
}
