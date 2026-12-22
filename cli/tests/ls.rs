mod common;

use common::Server;
use serde_json::json;

fn seed() -> Server {
    let s = Server::with_spaces();
    s.api(
        "POST",
        "/api/labels",
        Some(json!({"id": "bug", "space_id": "w", "name": "bug", "color": "#ff0000"})),
    );
    s.area("around", "Around");
    s.api(
        "POST",
        "/api/projects",
        Some(json!({"id": "launch", "space_id": "w", "name": "Launch", "areas": ["around"]})),
    );
    for (id, fields) in [
        (
            "a",
            json!({"space_id": "w", "title": "Fix login bug", "priority": 1, "labels": ["bug"], "project_id": "launch", "estimate": 45}),
        ),
        (
            "b",
            json!({"space_id": "w", "title": "Write launch post", "status": "in_progress", "priority": 3, "estimate": 90}),
        ),
        (
            "c",
            json!({"space_id": "p", "title": "Buy groceries", "due": "2020-01-01"}),
        ),
        (
            "a1",
            json!({"space_id": "w", "title": "Reproduce it", "parent_id": "a", "status": "done"}),
        ),
    ] {
        let mut body = fields;
        body["id"] = json!(id);
        s.api("POST", "/api/tasks", Some(body));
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
        .map(|i| i["identifier"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn filters() {
    let s = seed();
    assert_eq!(
        ids(&s, &[]),
        ["WRK-1", "WRK-2", "PER-1"],
        "open tasks, all spaces"
    );
    assert_eq!(ids(&s, &["--all"]), ["WRK-1", "WRK-2", "PER-1", "WRK-3"]);
    assert_eq!(ids(&s, &["-s", "per"]), ["PER-1"]);
    assert_eq!(ids(&s, &["--status", "done"]), ["WRK-3"]);
    assert_eq!(
        ids(&s, &["--status", "started,todo", "-s", "work"]),
        ["WRK-1", "WRK-2"]
    );
    assert_eq!(ids(&s, &["-p", "urgent"]), ["WRK-1"]);
    assert_eq!(ids(&s, &["-l", "BUG"]), ["WRK-1"]);
    assert_eq!(ids(&s, &["--project", "launch"]), ["WRK-1"]);
    assert_eq!(ids(&s, &["--due", "today"]), ["PER-1"]);
    assert_eq!(ids(&s, &["--parent", "wrk-1", "-a"]), ["WRK-3"]);
    assert_eq!(ids(&s, &["--top", "-a"]), ["WRK-1", "WRK-2", "PER-1"]);
    assert_eq!(ids(&s, &["-q", "launch"]), ["WRK-2"]);
    assert_eq!(ids(&s, &["-n", "1"]), ["WRK-1"]);
    assert_eq!(ids(&s, &["--unestimated"]), ["PER-1"]);
    assert_eq!(ids(&s, &["--inbox"]), ["WRK-2", "PER-1"], "no project");

    s.slate(&["use", "PER"]).ok();
    assert_eq!(ids(&s, &[]), ["PER-1"], "the default space");
    assert_eq!(ids(&s, &["-s", "all"]), ["WRK-1", "WRK-2", "PER-1"]);
}

#[test]
fn text_rows() {
    let s = seed();
    let out = s.slate(&["ls", "-s", "WRK"]).ok();
    assert_eq!(
        out,
        "WRK-1  ○ Todo         Urgent  Fix login bug  #bug @Launch 1/1 ~45m\n\
         WRK-2  ◐ In progress  Medium  Write launch post  ~1h30\n"
    );
    assert_eq!(s.slate(&["ls", "-q", "nothing"]).ok(), "No tasks.\n");
}

#[test]
fn bad_filters_say_why() {
    let s = seed();
    for (args, msg) in [
        (&["ls", "--status", "later"][..], "unknown status \"later\""),
        (&["ls", "-l", "nope"][..], "no label \"nope\""),
        (&["ls", "--project", "nope"][..], "no project \"nope\""),
        (&["ls", "--due", "someday"][..], "can't read the date"),
        (&["ls", "--parent", "WRK-99"][..], "no task WRK-99"),
    ] {
        let run = s.slate(args);
        assert_eq!(run.code(), 1, "{args:?}");
        assert!(run.stderr().contains(msg), "{args:?}: {}", run.stderr());
    }
}
