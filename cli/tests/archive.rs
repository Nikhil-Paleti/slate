mod common;

use common::Server;
use serde_json::{Value, json};

fn seed() -> Server {
    let s = Server::with_spaces();
    s.area("life", "Life");
    s.api(
        "POST",
        "/api/projects",
        Some(json!({"id": "home", "space_id": "p", "name": "Home", "areas": ["life"]})),
    );
    for (id, fields) in [
        ("a", json!({"space_id": "p", "title": "Pay rent"})),
        (
            "b",
            json!({"space_id": "p", "title": "Paint the hall", "project_id": "home"}),
        ),
    ] {
        let mut body = fields;
        body["id"] = json!(id);
        s.api("POST", "/api/tasks", Some(body));
    }
    s
}

fn titles(s: &Server, args: &[&str]) -> Vec<String> {
    let mut all = vec!["ls", "-s", "all", "--json"];
    all.extend_from_slice(args);
    s.slate(&all).json()["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["title"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn tasks_can_be_archived_and_brought_back() {
    let s = seed();
    let out = s.slate(&["archive", "PER-1"]).ok();
    assert!(out.contains("Pay rent"), "{out}");
    assert_eq!(titles(&s, &[]), ["Paint the hall"]);
    assert_eq!(titles(&s, &["--archived"]), ["Pay rent"]);
    assert_eq!(titles(&s, &["--with-archived"]).len(), 2);
    let shown = s.slate(&["ls", "-s", "all", "--archived"]).ok();
    assert!(shown.contains("archived"), "{shown}");

    let task = s.slate(&["unarchive", "PER-1", "--json"]).json();
    let task = if task.is_array() {
        task[0].clone()
    } else {
        task
    };
    assert_eq!(task["archived_at"], Value::Null, "{task}");
    assert_eq!(titles(&s, &[]).len(), 2);
}

#[test]
fn a_topic_takes_its_tasks_along() {
    let s = seed();
    let out = s.slate(&["topic", "close", "home"]).ok();
    assert!(out.contains("Closed topic Home"), "{out}");
    assert_eq!(titles(&s, &[]), ["Pay rent"]);
    let topics = s.slate(&["topics", "-s", "all", "--json"]).json();
    assert_eq!(topics["projects"], json!([]));
    let topics = s
        .slate(&["topics", "-s", "all", "--closed", "--json"])
        .json();
    assert_eq!(topics["projects"][0]["name"], "Home");
    let all = s.slate(&["topics", "-s", "all", "--all"]).ok();
    assert!(all.contains("Home  done"), "{all}");

    // Still found by name, to bring it back.
    let out = s.slate(&["topic", "reopen", "home"]).ok();
    assert!(out.contains("Reopened topic Home"), "{out}");
    assert_eq!(titles(&s, &[]).len(), 2);

    // The old words, and a new task, which reopens it.
    s.slate(&["topic", "archive", "home"]).ok();
    let out = s
        .slate(&["add", "-s", "PER", "--topic", "home", "Hang the lamp"])
        .ok();
    assert!(out.ends_with("Reopened Home\n"), "{out}");
    assert_eq!(titles(&s, &[]).len(), 3);
}

#[test]
fn an_area_closes_with_its_topics_and_reopens() {
    let s = seed();
    let out = s.slate(&["area", "close", "life"]).ok();
    assert_eq!(out, "Life  closed\n");
    assert_eq!(titles(&s, &[]), ["Pay rent"]);
    let out = s.slate(&["topics", "-s", "all", "--closed"]).ok();
    assert!(out.contains("Home  closed"), "{out}");
    let out = s.slate(&["area", "reopen", "life"]).ok();
    assert_eq!(out, "Life  active\n");
    assert_eq!(titles(&s, &[]).len(), 2);
}
