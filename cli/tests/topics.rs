mod common;

use common::Server;
use serde_json::json;

#[test]
fn topics_with_progress() {
    let s = Server::new();
    s.space("life", "Life");
    let made = s
        .slate(&["topic", "add", "Kitchen redo", "-s", "life", "--json"])
        .json();
    assert_eq!(made["status"], "active");
    assert_eq!(made["position"], "i");
    let second = s
        .slate(&[
            "topic", "add", "Taxes", "--status", "planned", "-s", "life", "--json",
        ])
        .json();
    assert_eq!(second["position"], "r", "goes after the first");

    let run = s.slate(&["topic", "add", "taxes", "-s", "life"]);
    assert_eq!(run.stderr(), "slate: there's already a topic \"taxes\"\n");

    let id = made["id"].as_str().unwrap();
    for (n, status) in [("a", "done"), ("b", "todo"), ("c", "canceled")] {
        s.task(json!({"id": n, "title": n, "topic_id": id, "status": status, "estimate": 30}));
    }
    let out = s.slate(&["topics"]).ok();
    assert_eq!(
        out,
        "Kitchen redo  active   1/2 █████░░░░░ 50%\nTaxes         planned  no tasks\n"
    );
    let out = s.slate(&["topics"]).ok();
    assert!(out.starts_with("Kitchen redo"), "{out}");

    s.slate(&["topic", "edit", "taxes", "--before", "kitchen"])
        .ok();
    let out = s.slate(&["topics"]).ok();
    assert!(out.starts_with("Taxes"), "{out}");
    s.slate(&["topic", "edit", "taxes", "--after", "kitchen"])
        .ok();
    let out = s.slate(&["topics"]).ok();
    assert!(out.starts_with("Kitchen redo"), "{out}");
    for (color, kept) in [("Teal", "teal"), ("none", "")] {
        let edited = s.slate(&["topic", "edit", "taxes", "--color", color, "--json"]);
        assert_eq!(edited.json()["color"], kept);
    }

    assert_eq!(
        s.slate(&["topic", "rm", "tax"]).ok(),
        "Deleted topic Taxes. slate topic restore \"Taxes\" brings it back.\n"
    );
    assert!(!s.slate(&["topics", "--all"]).ok().contains("Taxes"));
    let back = s.slate(&["topic", "restore", "taxes", "--json"]).json();
    assert_eq!(back["id"], second["id"]);
    let run = s.slate(&["topic", "restore", "taxes"]);
    assert_eq!(run.stderr(), "slate: no deleted topic \"taxes\"\n");

    let edited = s
        .slate(&[
            "topic", "edit", "kitchen", "--status", "complete", "--name", "Kitchen", "--json",
        ])
        .json();
    assert_eq!(edited["status"], "done");
    assert_eq!(edited["name"], "Kitchen");
    let out = s.slate(&["topics"]).ok();
    assert!(!out.contains("Kitchen"), "done topics are hidden: {out}");
    let out = s.slate(&["topics", "--all"]).ok();
    assert!(out.contains("Kitchen"), "{out}");

    let run = s.slate(&["topic", "edit", "nowhere", "--status", "done"]);
    assert_eq!(run.stderr(), "slate: no topic \"nowhere\"\n");
}

#[test]
fn labels() {
    let s = Server::new();
    let made = s.slate(&["label", "add", "#errand", "--json"]).json();
    assert_eq!(made["name"], "errand");
    assert_eq!(
        made["space_id"],
        serde_json::Value::Null,
        "every label is shared"
    );
    let urgent = s
        .slate(&["label", "add", "urgent", "--color", "FF0000", "--json"])
        .json();
    assert_eq!(urgent["color"], "#ff0000");

    let run = s.slate(&["label", "add", "Errand"]);
    assert_eq!(run.stderr(), "slate: there's already a label \"Errand\"\n");
    let run = s.slate(&["label", "add", "x", "--color", "red"]);
    assert_eq!(run.stderr(), "slate: \"#red\" isn't a #rrggbb colour\n");

    let out = s.slate(&["labels"]).ok();
    assert_eq!(out, "● errand\n● urgent\n");
    let json = s.slate(&["labels", "--json"]).json();
    assert_eq!(json["labels"].as_array().unwrap().len(), 2);
    // Scripts that asked for a shared one still can.
    s.slate(&["label", "add", "home", "--shared"]).ok();
}

#[test]
fn renames_and_deletes_a_label() {
    let s = Server::new();
    for name in ["errand", "money"] {
        s.slate(&["label", "add", name]).ok();
    }
    s.slate(&["add", "Buy screws 10m fri #errand"]).ok();
    assert_eq!(
        s.slate(&["label", "rename", "#errand", "Errands"]).ok(),
        "Renamed label errand to Errands\n"
    );
    let run = s.slate(&["label", "rename", "money", "errands"]);
    assert_eq!(run.stderr(), "slate: a label \"errands\" already exists\n");
    assert!(s.slate(&["ls"]).ok().contains("#Errands"));

    assert_eq!(
        s.slate(&["label", "rm", "errands"]).ok(),
        "Deleted label Errands. slate label restore \"Errands\" brings it back.\n"
    );
    assert_eq!(s.slate(&["labels"]).ok(), "● money\n");
    let out = s.slate(&["ls"]).ok();
    assert!(out.contains("Buy screws") && !out.contains('#'), "{out}");
    let run = s.slate(&["label", "rm", "errands"]);
    assert_eq!(run.stderr(), "slate: no label \"errands\"\n");

    s.slate(&["label", "restore", "errands"]).ok();
    assert!(s.slate(&["ls"]).ok().contains("#Errands"));
}

#[test]
fn makes_a_topic_a_space() {
    let s = Server::new();
    s.space("life", "Life");
    let body = json!({"id": "launch", "name": "Launch", "spaces": ["life"]});
    s.api("POST", "/api/v2/topics", Some(body));
    s.slate(&["add", "Write the post 1h fri @launch"]).ok();
    let run = s.slate(&["topic", "make-space", "nope"]);
    assert!(run.stderr().contains("no topic"), "{}", run.stderr());

    assert_eq!(
        s.slate(&["topic", "make-space", "lau"]).ok(),
        "Launch is a space now, not a topic\n"
    );
    assert_eq!(s.slate(&["topics", "-a"]).ok(), "No topics.\n");
    let out = s.slate(&["ls", "-s", "launch"]).ok();
    assert!(out.contains("Write the post"), "{out}");
}
