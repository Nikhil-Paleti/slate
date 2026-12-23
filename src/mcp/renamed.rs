//! Old names agents may still send. Areas were called interests, topics
//! projects, and `no_area` asked for the Inbox, before everything was in
//! the Inbox. A closed topic or area was archived. A client that remembers the old tools keeps working: a call
//! is put in today's names before anything reads it. Tools are only offered
//! by today's names.

use serde_json::{Map, Value, json};

/// Today's name for a tool.
pub fn tool(name: &str) -> &str {
    match name {
        "create_project" => "create_topic",
        "update_project" => "update_topic",
        "list_interests" => "list_areas",
        "create_interest" => "create_area",
        "update_interest" => "update_area",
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
        _ => None,
    }
}

/// `args` for `tool` (today's name) with today's names in it. An argument
/// sent under both names keeps today's.
pub fn args(tool: &str, args: &mut Value) {
    let Some(o) = args.as_object_mut() else {
        return;
    };
    // What's put in areas takes several now; what's in one, or filtered by
    // one, still names one.
    let several = matches!(
        tool,
        "create_task" | "update_task" | "create_topic" | "update_topic"
    );
    rename(o, "project", "topic", |v| v);
    if several {
        rename(o, "interest", "areas", |v| match v {
            Value::Null => json!([]),
            one => json!([one]),
        });
    } else {
        rename(o, "interest", "area", |v| v);
    }
    match tool {
        "update_topic" => rename(o, "archived", "closed", |v| v),
        "list_areas" | "create_area" | "update_area"
            if o.get("state") == Some(&json!("archived")) =>
        {
            o.insert("state".into(), json!("closed"));
        }
        "list_tasks" => rename(o, "inbox", "no_area", |v| v),
        "search" if o.get("kind").is_some_and(|k| k == "project") => {
            o.insert("kind".into(), json!("topic"));
        }
        "update_tasks" => {
            for (part, like) in [("where", "list_tasks"), ("set", "update_task")] {
                if let Some(v) = o.get_mut(part) {
                    self::args(like, v);
                }
            }
        }
        "batch" => {
            for step in o
                .get_mut("steps")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                let name = self::tool(step["tool"].as_str().unwrap_or_default()).to_owned();
                if let Some(a) = step.get_mut("args") {
                    self::args(&name, a);
                }
                if let Some(t) = step.get_mut("tool") {
                    *t = json!(name);
                }
            }
        }
        _ => {}
    }
}

/// `get_context`'s answer with the old names beside today's, for a CLI that
/// reads those. Agents get today's alone.
pub fn context_with_old(mut v: Value) -> Value {
    let both = |o: &mut Value| {
        for (now, old) in [
            ("topics", "projects"),
            ("areas", "interests"),
            ("no_area", "inbox"),
        ] {
            if let Some(x) = o.get(now).cloned() {
                o[old] = x;
            }
        }
    };
    v["spaces"]
        .as_array_mut()
        .into_iter()
        .flatten()
        .for_each(both);
    both(&mut v["shared"]);
    v
}

fn rename(o: &mut Map<String, Value>, from: &str, to: &str, value: impl Fn(Value) -> Value) {
    if let Some(v) = o.remove(from)
        && !o.contains_key(to)
    {
        o.insert(to.into(), value(v));
    }
}

/// An answer from slate's own readers, which keep the stored names, in the
/// names agents use. Only keys change.
pub fn answer(v: Value) -> Value {
    match v {
        Value::Array(a) => Value::Array(a.into_iter().map(answer).collect()),
        Value::Object(o) => Value::Object(
            o.into_iter()
                .map(|(k, v)| {
                    let k = match k.as_str() {
                        "interests" => "areas".to_owned(),
                        "interest" => "area".to_owned(),
                        "projects" => "topics".to_owned(),
                        "project" => "topic".to_owned(),
                        _ => k,
                    };
                    (k, answer(v))
                })
                .collect(),
        ),
        v => v,
    }
}

#[cfg(test)]
mod tests {
    use crate::mcp::test::{seed, tool};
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
                {"tool": "create_project", "args": {"space": "PER", "name": "Parser", "interest": "Rust"}, "as": "p"},
                {"tool": "create_task", "args": {"space": "PER", "title": "Lex it", "project": "@p"}},
                {"tool": "create_task", "args": {"space": "PER", "title": "Read the book", "interest": "Rust"}}
            ]}),
        )
        .await;
        assert_eq!(out["steps"][0]["item"]["areas"], json!(["Rust"]));
        let t = tool(&app, "list_tasks", json!({"interest": "Rust"})).await;
        assert_eq!(crate::mcp::test::flat(&t, "tasks").len(), 2, "{t}");
        let t = tool(&app, "list_tasks", json!({"inbox": true})).await;
        assert_eq!(crate::mcp::test::flat(&t, "tasks")[0]["id"], "00000003");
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
        assert_eq!(t["areas"], json!([]));
        let s = tool(
            &app,
            "search",
            json!({"query": "parser", "kind": "project"}),
        )
        .await;
        assert_eq!(s["results"][0]["kind"], "topic");
        assert_eq!(
            tool(&app, "list_interests", json!({})).await["areas"][0]["name"],
            "Rust"
        );
    }
}
