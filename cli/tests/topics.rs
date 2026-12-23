mod common;

use common::Server;
use serde_json::json;

#[test]
fn topics_with_progress() {
    let s = Server::with_spaces();
    s.area("life", "Life");
    let made = s
        .slate(&[
            "topic",
            "add",
            "Kitchen redo",
            "-s",
            "per",
            "-a",
            "life",
            "--json",
        ])
        .json();
    assert_eq!(made["status"], "active");
    assert_eq!(made["space_id"], "p");
    assert_eq!(made["position"], "i");
    let second = s
        .slate(&[
            "topic", "add", "Taxes", "-s", "per", "--status", "planned", "-a", "life", "--json",
        ])
        .json();
    assert_eq!(second["position"], "r", "goes after the first");

    let run = s.slate(&["topic", "add", "taxes", "-s", "per", "-a", "life"]);
    assert_eq!(run.stderr(), "slate: there's already a topic \"taxes\"\n");

    let id = made["id"].as_str().unwrap();
    for (n, status) in [("a", "done"), ("b", "todo"), ("c", "canceled")] {
        s.api(
            "POST",
            "/api/tasks",
            Some(json!({"id": n, "space_id": "p", "title": n, "project_id": id, "status": status, "estimate": 30})),
        );
    }
    let out = s.slate(&["topics", "-s", "per"]).ok();
    assert_eq!(
        out,
        "Kitchen redo  active   1/2 █████░░░░░ 50%\nTaxes         planned  no tasks\n"
    );
    let out = s.slate(&["projects"]).ok();
    assert!(out.starts_with("PER  Kitchen redo"), "{out}");

    let taxes = second["id"].as_str().unwrap();
    s.slate(&["topic", "edit", "taxes", "--before", "kitchen"])
        .ok();
    let out = s.slate(&["topics", "-s", "per"]).ok();
    assert!(out.starts_with("Taxes"), "{out}");

    let out = s.slate(&["topic", "rm", "tax"]).ok();
    assert_eq!(
        out,
        "Deleted topic Taxes. slate topic restore \"Taxes\" brings it back.\n"
    );
    assert!(!s.slate(&["topics", "--all"]).ok().contains("Taxes"));
    let back = s.slate(&["topic", "restore", "taxes", "--json"]).json();
    assert_eq!(back["id"], taxes);
    let run = s.slate(&["topic", "restore", "taxes"]);
    assert_eq!(run.stderr(), "slate: no deleted topic \"taxes\"\n");

    for (color, kept) in [("teal", "teal"), ("none", "")] {
        let edited = s.slate(&["topic", "edit", "taxes", "--color", color, "--json"]);
        assert_eq!(edited.json()["color"], kept);
    }
    let edited = s
        .slate(&[
            "topic", "edit", "kitchen", "--status", "complete", "--name", "Kitchen", "--json",
        ])
        .json();
    assert_eq!(edited["status"], "done");
    assert_eq!(edited["name"], "Kitchen");
    let out = s.slate(&["topics", "-s", "per"]).ok();
    assert!(!out.contains("Kitchen"), "done topics are hidden: {out}");
    let out = s.slate(&["topics", "-s", "per", "--all"]).ok();
    assert!(out.contains("Kitchen"), "{out}");

    let run = s.slate(&["topic", "edit", "nowhere", "--status", "done"]);
    assert_eq!(run.stderr(), "slate: no topic \"nowhere\"\n");
}

#[test]
fn labels() {
    let s = Server::with_spaces();
    let made = s
        .slate(&["label", "add", "#errand", "-s", "per", "--json"])
        .json();
    assert_eq!(made["name"], "errand");
    assert_eq!(made["space_id"], "p");
    let shared = s
        .slate(&[
            "label", "add", "urgent", "--shared", "--color", "FF0000", "--json",
        ])
        .json();
    assert_eq!(shared["space_id"], serde_json::Value::Null);
    assert_eq!(shared["color"], "#ff0000");

    let run = s.slate(&["label", "add", "Errand", "-s", "per"]);
    assert_eq!(run.stderr(), "slate: there's already a label \"Errand\"\n");
    let run = s.slate(&["label", "add", "x", "-s", "per", "--color", "red"]);
    assert_eq!(run.stderr(), "slate: \"#red\" isn't a #rrggbb colour\n");

    let out = s.slate(&["labels", "-s", "per"]).ok();
    assert!(out.contains("● errand  PER"), "{out}");
    assert!(out.contains("● urgent  shared"), "{out}");
    let json = s.slate(&["labels", "-s", "wrk", "--json"]).json();
    assert_eq!(
        json["labels"].as_array().unwrap().len(),
        1,
        "only the shared one"
    );
}
