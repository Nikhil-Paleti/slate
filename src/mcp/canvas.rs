//! Tools for canvases: `get_canvas` reads one as an outline. Agents name a
//! canvas by its project or interest and never give coordinates.

use rusqlite::Connection;
use serde_json::{Map, Value, json};

use super::names::Names;
use super::tools::{Ctx, ToolError, ToolResult};
use crate::canvas::{self, Home};

/// The `project` and `interest` arguments that name a canvas.
pub fn home_props(what: &str) -> Map<String, Value> {
    let props = json!({
        "project": { "type": "string", "description": format!("Project name or id whose canvas {what}. Give this or interest.") },
        "interest": { "type": "string", "description": format!("Interest name or id (see list_interests) whose canvas {what}. Give this or project.") }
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

/// The canvas an agent named, and its home's name.
pub fn home(c: &Connection, names: &Names, args: &Value) -> Result<(Home, String), ToolError> {
    match (&args["project"], &args["interest"]) {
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
            "say whose canvas: give a project or an interest".into(),
        )),
        (Value::String(_), Value::String(_)) => {
            Err(ToolError("give a project or an interest, not both".into()))
        }
        _ => Err(ToolError("project and interest are names".into())),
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

/// A canvas's outline as agents see it, tasks named by their short ids.
pub fn outline(c: &Connection, names: &Names, home: &Home, name: &str) -> Result<Value, ToolError> {
    let visible = |space: &str| names.space_key(space).is_some();
    let named = |h: &Home| home_name(c, names, h);
    let mut out = canvas::outline(c, home, &visible, &named)?;
    let (of, key) = match home {
        Home::Project(_) => ("project", "project"),
        Home::Interest(_) => ("interest", "interest"),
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
    use serde_json::json;

    #[tokio::test]
    async fn an_empty_canvas_lists_its_unplaced_work() {
        let app = TestApp::new().await;
        seed(&app).await;
        let out = tool(&app, "get_canvas", json!({"project": "Launch"})).await;
        assert_eq!(out["project"], "Launch");
        assert_eq!(out["frames"], json!([]));
        assert_eq!(out["cards"], json!([]));
        // The done task stays off the tray.
        assert_eq!(
            out["unplaced"],
            json!([{"task": "WRK-1", "title": "Fix login bug", "status": "backlog"}])
        );

        let e = tool_error(&app, "get_canvas", json!({})).await;
        assert!(e.contains("give a project or an interest"), "{e}");
        let e = tool_error(&app, "get_canvas", json!({"project": "Lanch"})).await;
        assert!(e.contains("Launch"), "suggests the right one: {e}");
    }

    #[tokio::test]
    async fn the_outline_puts_cards_in_their_frames_and_lists_links() {
        let app = TestApp::new().await;
        seed(&app).await;
        let post = |uri: &'static str, body: serde_json::Value| {
            let app = &app;
            async move {
                let (status, out) = app
                    .request_with(Method::POST, uri, Some(body), &crate::mcp::test::ME)
                    .await;
                assert!(status.is_success(), "{status} {out}");
            }
        };
        post("/api/tasks", json!({"id": "d", "space_id": "w", "title": "Read the RFC", "kind": "note", "project_id": "launch"})).await;
        let rows = [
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
        ];
        let changes: Vec<serde_json::Value> = rows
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
        tool(
            &app,
            "link_tasks",
            json!({"from": "WRK-3", "to": "WRK-1", "kind": "source"}),
        )
        .await;
        tool(
            &app,
            "link_tasks",
            json!({"from": "WRK-1", "to": "PER-1", "kind": "blocks"}),
        )
        .await;
        let out = tool(&app, "get_canvas", json!({"project": "Launch"})).await;
        assert_eq!(
            out["frames"],
            json!([{"frame": "f", "name": "Reading", "cards": [
                {"task": "WRK-3", "title": "Read the RFC", "kind": "note"}
            ]}])
        );
        assert_eq!(
            out["cards"],
            json!([{"task": "WRK-1", "title": "Fix login bug", "status": "backlog"}])
        );
        assert_eq!(out["unplaced"], json!([]));
        assert_eq!(
            out["links"],
            json!([
                {"from": "WRK-3", "kind": "source", "to": "WRK-1"},
                {"from": "WRK-1", "kind": "blocks", "to": "PER-1", "off_canvas": true}
            ])
        );
    }
}
