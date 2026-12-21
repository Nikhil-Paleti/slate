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
            "space": { "type": "string", "description": "Space key or name. Leave out for every space." },
            "project": { "type": "string", "description": "Project name or id: its tasks and notes, and the project itself." },
            "interest": { "type": "string", "description": "Interest name or id: its work, where a task in a project counts for the project's interest." },
            "kind": { "type": "string", "enum": ["task", "note", "project"], "description": "Only these. Default: all three." },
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
            "from": { "type": "string", "description": "First day, YYYY-MM-DD, like 2026-01-01 for a year." },
            "to": { "type": "string", "description": "Last day, YYYY-MM-DD, included. Default today." },
            "space": { "type": "string", "description": "Space key or name. Leave out for every space." }
        },
        "required": ["from"],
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
        kind: arg("kind"),
        status,
        from: arg("from"),
        to: arg("to"),
        archived: arg("archived"),
        limit: Some(args["limit"].as_i64().unwrap_or(20).clamp(1, 200)),
        ..Default::default()
    };
    let (space, project, interest) = (arg("space"), arg("project"), arg("interest"));
    let mut q = crate::rest::search::query(params)?;
    let only = ctx.spaces.clone();
    ctx.engine
        .db
        .call(move |c| {
            let names = Names::load(c, only.as_deref())?;
            q.spaces = names.space_ids();
            let resolved = (|| -> Result<(), ToolError> {
                if let Some(s) = &space {
                    q.space = Some(names.space(s)?.id.clone());
                }
                if let Some(p) = &project {
                    q.project = Some(names.project(p, q.space.as_deref())?.id.clone());
                }
                if let Some(i) = &interest {
                    q.interest = Some(
                        crate::interests::resolve(c, i)
                            .map_err(|e| ToolError(e.to_string()))?
                            .ok_or_else(|| {
                                ToolError(format!("no interest {i:?}; see list_interests"))
                            })?,
                    );
                }
                Ok(())
            })();
            if let Err(e) = resolved {
                return Ok(Err(e));
            }
            let found = match crate::search::run(c, &q) {
                Ok(found) => found,
                Err(e) => return Ok(Err(ToolError(e))),
            };
            let results: Vec<Value> = found
                .iter()
                .map(|r| {
                    let mut out = if r["kind"] == "project" {
                        let p = &r["project"];
                        let mut v = json!({
                            "kind": "project",
                            "name": p["name"],
                            "space": p["space_id"].as_str().and_then(|s| names.space_key(s)),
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

/// `review`.
pub async fn review(ctx: &Ctx<'_>, args: Value) -> ToolResult {
    let (start, end, from, to) =
        crate::rest::review::period(args["from"].as_str(), args["to"].as_str())?;
    let space = args["space"].as_str().map(str::to_owned);
    let only = ctx.spaces.clone();
    ctx.engine
        .db
        .call(move |c| {
            let names = Names::load(c, only.as_deref())?;
            let space = match space.as_deref().map(|s| names.space(s)) {
                Some(Ok(s)) => Some(s.id.clone()),
                Some(Err(e)) => return Ok(Err(e)),
                None => None,
            };
            let spaces = names.space_ids();
            let mut out = crate::review::review(
                c,
                start,
                end,
                crate::timer::now_ms(),
                space.as_deref(),
                spaces.as_deref(),
            )?;
            out["from"] = from.into();
            out["to"] = to.into();
            Ok(Ok(out))
        })
        .await?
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
            json!({"id": "WRK-2", "archived": true, "description": "Posted on the blog"}),
        )
        .await;

        let out = tool(&app, "search", json!({"query": "launch"})).await;
        let results = out["results"].as_array().unwrap();
        assert_eq!(results.len(), 2, "{out}");
        assert_eq!(results[0]["kind"], "project");
        assert_eq!(results[1]["id"], "WRK-2");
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
        let r = tool(&app, "review", json!({"from": today, "space": "WRK"})).await;
        assert_eq!(r["done"], 1, "{r}");
        assert_eq!(
            r["interests"][0]["projects"][0]["project"]["name"],
            "Launch"
        );
    }
}
