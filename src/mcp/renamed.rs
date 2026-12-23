//! Old names agents may still send. Spaces were called areas, and interests
//! before that; topics were projects, and `inbox` asked for what's in no
//! space, before everything was in the Inbox. A closed topic or space was
//! archived. A client that remembers the old tools keeps working: a call is
//! put in today's names before anything reads it. Tools are only offered by
//! today's names.

use serde_json::{Map, Value, json};

use super::old_space::OldSpaces;

/// Today's name for a tool.
pub fn tool(name: &str) -> &str {
    match name {
        "create_project" => "create_topic",
        "update_project" => "update_topic",
        "list_areas" | "list_interests" => "list_spaces",
        "create_area" | "create_interest" => "create_space",
        "update_area" | "update_interest" => "update_space",
        name => name,
    }
}

/// Why a tool that's gone can't be called, for a client that remembers it.
pub fn gone(name: &str) -> Option<&'static str> {
    match name {
        "start_timer" | "stop_timer" | "get_timer" => {
            Some("slate has no timers. When the work is done, add it with log_time.")
        }
        "set_budget" => Some(
            "slate has no weekly hours or budgets. Plan a task with its estimate and do_on instead.",
        ),
        // It took an old space and everything in it. remove_space is a new
        // name, so nothing an agent remembers can delete one of today's.
        "delete_space" => Some(
            "delete_space is gone, with the old spaces it deleted, and nothing was changed. If the owner asked to delete one of today's spaces, use remove_space.",
        ),
        _ => None,
    }
}

/// `args` for `tool` (today's name) with today's names in it. An argument
/// sent under both names keeps today's, but for `space` beside `area`: a
/// caller that says area means one of the old spaces by it. The error, for
/// the model, is about an old space.
pub fn args(tool: &str, args: &mut Value, old: &OldSpaces) -> Result<(), String> {
    let Some(o) = args.as_object_mut() else {
        return Ok(());
    };
    // What's put in spaces takes several now; what's in one, or filtered by
    // one, still names one.
    let several = matches!(
        tool,
        "create_task" | "update_task" | "create_topic" | "update_topic"
    );
    rename(o, "project", "topic", |v| v);
    for was in ["area", "interest"] {
        if several {
            rename(o, was, "spaces", |v| match v {
                Value::Null => json!([]),
                one => json!([one]),
            });
        } else {
            if o.contains_key(was) {
                o.remove("space");
            }
            rename(o, was, "space", |v| v);
        }
    }
    rename(o, "areas", "spaces", |v| v);
    rename(o, "add_areas", "add_spaces", |v| v);
    rename(o, "remove_areas", "remove_spaces", |v| v);
    old.read(tool, o)?;
    match tool {
        "update_settings" => rename(o, "area_view", "space_view", |v| v),
        "update_topic" => rename(o, "archived", "closed", |v| v),
        "list_spaces" | "create_space" | "update_space"
            if o.get("state") == Some(&json!("archived")) =>
        {
            o.insert("state".into(), json!("closed"));
        }
        "list_tasks" => {
            rename(o, "no_area", "no_space", |v| v);
            rename(o, "inbox", "no_space", |v| v);
        }
        "search" if o.get("kind").is_some_and(|k| k == "project") => {
            o.insert("kind".into(), json!("topic"));
        }
        "update_tasks" => {
            for (part, like) in [("where", "list_tasks"), ("set", "update_task")] {
                if let Some(v) = o.get_mut(part) {
                    self::args(like, v, old).map_err(|e| format!("{part}: {e}"))?;
                }
            }
        }
        "batch" => {
            for (n, step) in o
                .get_mut("steps")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
                .enumerate()
            {
                let name = self::tool(step["tool"].as_str().unwrap_or_default()).to_owned();
                if let Some(a) = step.get_mut("args") {
                    self::args(&name, a, old).map_err(|e| format!("step {}: {e}", n + 1))?;
                }
                if let Some(t) = step.get_mut("tool") {
                    *t = json!(name);
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn rename(o: &mut Map<String, Value>, from: &str, to: &str, value: impl Fn(Value) -> Value) {
    if let Some(v) = o.remove(from)
        && !o.contains_key(to)
    {
        o.insert(to.into(), value(v));
    }
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{items, seed, tool, tool_error};
    use crate::testutil::TestApp;
    use serde_json::json;

    #[tokio::test]
    async fn the_old_names_still_work() {
        let app = TestApp::new().await;
        seed(&app).await;
        let a = tool(&app, "create_interest", json!({"name": "Rust"})).await;
        assert_eq!(a["name"], "Rust");
        let out = tool(
            &app,
            "batch",
            json!({"steps": [
                {"tool": "create_project", "args": {"name": "Parser", "interest": "Rust"}, "as": "p"},
                {"tool": "create_task", "args": {"title": "Lex it", "project": "@p"}},
                {"tool": "create_task", "args": {"title": "Read the book", "interest": "Rust"}}
            ]}),
        )
        .await;
        assert_eq!(out["steps"][0]["item"]["spaces"], json!(["Rust"]));
        let t = tool(&app, "list_tasks", json!({"interest": "Rust"})).await;
        assert_eq!(items(&t, "tasks").len(), 2, "{t}");
        let t = tool(&app, "list_tasks", json!({"inbox": true})).await;
        assert_eq!(t["tasks"], json!([]), "all are in one");
        let p = tool(
            &app,
            "update_project",
            json!({"project": "Parser", "status": "paused"}),
        )
        .await;
        assert_eq!(p["status"], "paused");
        let t = tool(
            &app,
            "update_tasks",
            json!({"where": {"project": "Parser"}, "expect": 1, "set": {"project": null}}),
        )
        .await;
        assert!(t.to_string().contains("00000004"), "{t}");
        let t = tool(
            &app,
            "update_task",
            json!({"id": "00000005", "interest": null}),
        )
        .await;
        assert_eq!(t["spaces"], json!([]));
        let t = tool(
            &app,
            "update_task",
            json!({"id": "00000005", "add_areas": ["Rust", "Work"]}),
        )
        .await;
        assert_eq!(t["spaces"].as_array().unwrap().len(), 2, "{t}");
        let t = tool(&app, "list_tasks", json!({"area": "Rust"})).await;
        assert_eq!(items(&t, "tasks").len(), 2, "{t}");
        let s = tool(
            &app,
            "search",
            json!({"query": "parser", "kind": "project"}),
        )
        .await;
        assert_eq!(s["results"][0]["kind"], "topic");
        for old in ["list_interests", "list_areas"] {
            let out = tool(&app, old, json!({})).await;
            assert_eq!(out["spaces"][2]["name"], "Rust", "{old}");
        }
    }

    /// Calls from an agent that remembers the old spaces: PER held
    /// everything once, and WRK was one of several and became Work.
    #[tokio::test]
    async fn an_old_space_means_what_became_of_it() {
        let app = TestApp::new().await;
        seed(&app).await;
        app.engine
            .db
            .call(|c| {
                c.execute_batch(
                    "INSERT INTO retired_spaces (id, key, name, space_id) VALUES
                         ('o1', 'PER', 'Home base', NULL), ('o2', 'WRK', 'Office', 'w');",
                )?;
                Ok(())
            })
            .await
            .unwrap();
        // Where something new goes: nothing said, or the space it became.
        for (space, want) in [
            ("PER", json!([])),
            ("home base", json!([])),
            ("WRK", json!(["Work"])),
        ] {
            let t = tool(
                &app,
                "create_task",
                json!({"title": format!("From {space}"), "space": space}),
            )
            .await;
            assert_eq!(t["spaces"], want, "{t}");
        }
        let t = tool(
            &app,
            "create_task",
            json!({"title": "Both", "space": "WRK", "area": "Personal"}),
        )
        .await;
        assert_eq!(t["spaces"], json!(["Personal"]), "the area says more");
        let t = tool(
            &app,
            "update_task",
            json!({"id": t["id"], "space": "PER", "priority": "high"}),
        )
        .await;
        assert_eq!(
            (&t["priority"], &t["spaces"]),
            (&json!("high"), &json!(["Personal"]))
        );
        // Today's spaces go in `spaces`, so `space` with one is refused.
        for (name, args) in [
            ("create_task", json!({"title": "x", "space": "Work"})),
            ("create_topic", json!({"name": "x", "space": "Chess"})),
            ("update_task", json!({"id": "00000001", "space": "WRK"})),
        ] {
            let msg = tool_error(&app, name, args).await;
            assert!(
                msg.contains("say which spaces with spaces"),
                "{name}: {msg}"
            );
        }

        // As a filter, everything or the space it became. PER is the start
        // of Personal too, and doesn't mean that.
        let all = tool(&app, "list_tasks", json!({"space": "PER"})).await;
        assert_eq!(all, tool(&app, "list_tasks", json!({})).await);
        let work = tool(&app, "list_tasks", json!({"space": "WRK"})).await;
        assert_eq!(items(&work, "tasks").len(), 2, "{work}");
        let found = tool(
            &app,
            "search",
            json!({"query": "groceries", "space": "PER"}),
        )
        .await;
        assert_eq!(items(&found, "results").len(), 1, "{found}");
        let h = tool(
            &app,
            "create_habit",
            json!({"name": "Walk", "space": "PER"}),
        )
        .await;
        assert!(h.get("space").is_none(), "{h}");
        let args = json!({"name": "Stretch", "space": "PER", "area": "Work"});
        assert_eq!(tool(&app, "create_habit", args).await["space"], "Work");
        tool(
            &app,
            "create_label",
            json!({"name": "later", "space": "PER"}),
        )
        .await;

        // Nothing changes or deletes one of today's by an old one's key.
        let msg = tool_error(
            &app,
            "update_space",
            json!({"space": "PER", "name": "Mine"}),
        )
        .await;
        assert!(msg.contains("PER was one of the old spaces"), "{msg}");
        let msg = tool_error(&app, "delete_space", json!({"space": "PER"})).await;
        assert!(msg.contains("nothing was changed"), "{msg}");
        let step = json!({"tool": "delete_space", "args": {"space": "Personal"}});
        let msg = tool_error(&app, "batch", json!({ "steps": [step] })).await;
        assert!(msg.contains("step 1: delete_space is gone"), "{msg}");
        let step = json!({"tool": "update_space", "args": {"space": "WRK", "why": "x"}});
        let msg = tool_error(&app, "batch", json!({ "steps": [step] })).await;
        assert!(msg.contains("step 1: WRK was one"), "{msg}");
        let gym = tool(&app, "create_space", json!({"name": "Gym", "key": "GYM"})).await;
        assert_eq!(gym["name"], "Gym");
    }
}
