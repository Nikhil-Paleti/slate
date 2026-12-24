mod common;

use common::Server;
use serde_json::json;

fn seed() -> Server {
    let s = Server::new();
    s.space("life", "Life");
    s.api(
        "POST",
        "/api/v2/labels",
        Some(json!({"id": "bug", "name": "bug", "color": "#ff0000"})),
    );
    s.api(
        "POST",
        "/api/v2/topics",
        Some(json!({"id": "launch", "name": "Launch", "spaces": ["life"]})),
    );
    for (id, fields) in [
        (
            "a",
            json!({"title": "Fix login bug", "priority": 1, "labels": ["bug"], "topic_id": "launch", "estimate": 45}),
        ),
        (
            "b",
            json!({"title": "Write launch post", "status": "in_progress", "priority": 3, "estimate": 90}),
        ),
        ("c", json!({"title": "Buy groceries", "due": "2020-01-01"})),
        (
            "a1",
            json!({"title": "Reproduce it", "parent_id": "a", "status": "done"}),
        ),
    ] {
        let mut body = fields;
        body["id"] = json!(id);
        if id == "c" {
            s.unplanned(body);
        } else {
            s.task(body);
        }
    }
    s
}

fn ids(s: &Server, args: &[&str]) -> Vec<String> {
    let mut all = vec!["ls", "--json"];
    all.extend_from_slice(args);
    s.slate(&all).json()["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["short_id"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn filters() {
    let s = seed();
    assert_eq!(
        ids(&s, &[]),
        ["task-001", "task-002", "task-003"],
        "open tasks"
    );
    assert_eq!(
        ids(&s, &["--all"]),
        ["task-001", "task-002", "task-003", "task-004"]
    );
    assert_eq!(ids(&s, &["--status", "done"]), ["task-004"]);
    assert_eq!(
        ids(&s, &["--status", "started,todo"]),
        ["task-001", "task-002"]
    );
    assert_eq!(ids(&s, &["-p", "urgent"]), ["task-001"]);
    assert_eq!(ids(&s, &["-l", "BUG"]), ["task-001"]);
    assert_eq!(ids(&s, &["--topic", "launch"]), ["task-001"]);
    assert_eq!(ids(&s, &["--due", "today"]), ["task-003"]);
    s.slate(&["link", "task-001", "related", "task-004"]).ok();
    for flag in ["--related", "--parent"] {
        assert_eq!(ids(&s, &[flag, "task-001", "-a"]), ["task-004"], "{flag}");
    }
    assert_eq!(
        ids(&s, &["--top", "-a"]),
        ["task-001", "task-002", "task-003"]
    );
    assert_eq!(ids(&s, &["-q", "launch"]), ["task-002"]);
    assert_eq!(ids(&s, &["-n", "1"]), ["task-001"]);
    assert_eq!(ids(&s, &["--needs-plan"]), ["task-003"]);
    assert_eq!(
        ids(&s, &["--no-space"]),
        ["task-002", "task-003"],
        "no topic"
    );
}

#[test]
fn text_rows() {
    let s = seed();
    let out = s.slate(&["ls"]).ok();
    assert_eq!(
        out,
        "task-001  ○ Todo         Urgent  Fix login bug  #bug @Launch 1/1 ~45m Jan 2 2030\n\
         task-002  ◐ In progress  Medium  Write launch post  ~1h30 Jan 2 2030\n\
         task-003  ◌ Backlog      ·       Buy groceries  no plan due Jan 1 2020\n"
    );
    assert_eq!(
        s.slate(&["ls", "-q", "nothing"]).ok(),
        "No tasks or notes.\n"
    );
}

#[test]
fn notes_in_their_own_group() {
    let s = seed();
    for body in [
        json!({"title": "Press list", "status": null, "topic_id": "launch"}),
        json!({"title": "Knife guide", "status": null, "space_id": "life", "description": "https://example.com/knives"}),
    ] {
        s.api("POST", "/api/v2/tasks", Some(body));
    }
    assert_eq!(
        s.slate(&["ls", "-s", "life"]).ok(),
        "task-001  ○ Todo  Urgent  Fix login bug  #bug @Launch 1/1 ~45m Jan 2 2030\n\
         \n\
         Notes 2\n  \
         task-005 Press list  in Launch\n  \
         task-006 Knife guide  https://example.com/knives\n"
    );
    let notes = ["task-005", "task-006"];
    assert_eq!(ids(&s, &["--notes"]), notes);
    assert_eq!(ids(&s, &["--status", "note"]), notes);
    assert_eq!(ids(&s, &["--status", "done,note"]).len(), 3);
    assert_eq!(ids(&s, &[]).len(), 5, "tasks and notes");
    assert_eq!(ids(&s, &["--all"]).len(), 6);
    assert_eq!(ids(&s, &["--tasks"]).len(), 3);
    assert_eq!(ids(&s, &["--tasks", "--all"]).len(), 4);
    for only_tasks in [
        &["--needs-plan"][..],
        &["-p", "none"],
        &["--on", "2099-01-01"],
        &["--due", "2099-01-01"],
        &["--blocked"],
    ] {
        for id in ids(&s, only_tasks) {
            assert!(!notes.contains(&id.as_str()), "{only_tasks:?}: {id}");
        }
    }
    let out = s.slate(&["ls", "--notes", "-q", "nothing"]).ok();
    assert_eq!(out, "No notes.\n");
}

#[test]
fn bad_filters_say_why() {
    let s = seed();
    for (args, msg) in [
        (&["ls", "--status", "later"][..], "unknown status \"later\""),
        (&["ls", "-l", "nope"][..], "no label \"nope\""),
        (&["ls", "--topic", "nope"][..], "no topic \"nope\""),
        (&["ls", "--due", "someday"][..], "can't read the date"),
        (&["ls", "--related", "task-099"][..], "no task task-099"),
    ] {
        let run = s.slate(args);
        assert_eq!(run.code(), 1, "{args:?}");
        assert!(run.stderr().contains(msg), "{args:?}: {}", run.stderr());
    }
}
