mod common;

use common::Server;
use serde_json::json;

fn seed() -> Server {
    let s = Server::new();
    s.space("life", "Life");
    s.api(
        "POST",
        "/api/v2/labels",
        Some(json!({"id": "errand", "name": "errand", "color": "#ff0000"})),
    );
    s.api(
        "POST",
        "/api/v2/topics",
        Some(json!({"id": "home", "name": "Home", "spaces": ["life"]})),
    );
    s
}

#[test]
fn adds_from_a_quick_add_line() {
    let s = seed();
    let task = s
        .slate(&[
            "add",
            "Renew car registration 45m 2030-01-02 !high #errand #car due 2030-01-04 @home",
            "--json",
        ])
        .json();
    assert_eq!(task["short_id"], "task-001");
    assert_eq!(task["title"], "Renew car registration");
    assert_eq!(task["priority"], 2);
    assert_eq!(task["topic_id"], "home");
    assert_eq!(task["due"], "2030-01-04");
    assert_eq!(task["status"], "todo");
    assert_eq!(task["estimate"], 45);
    assert_eq!(task["do_on"], "2030-01-02");
    let labels = task["labels"].as_array().unwrap();
    assert_eq!(labels[0], "errand");
    let made = s.api(
        "GET",
        &format!("/api/v2/labels/{}", labels[1].as_str().unwrap()),
        None,
    );
    assert_eq!(made["name"], "car");
}

#[test]
fn text_output_and_flags() {
    let s = seed();
    let out = s
        .slate(&[
            "add", "Call", "the", "bank", "-p", "urgent", "-l", "errand", "--topic", "home",
            "--status", "started", "-e", "20m", "--on", "today",
        ])
        .ok();
    assert_eq!(
        out,
        "Added task-001  ◐ In progress  Urgent  Call the bank  #errand @Home ~20m today\n"
    );
    let task = s.api("GET", "/api/v2/tasks/task-001", None);
    assert_eq!(task["description"], "");
}

#[test]
fn says_what_a_task_is_related_to_and_blocked_by() {
    let s = seed();
    s.slate(&["add", "Ship v1 2h fri @Home"]).ok();
    let task = s
        .slate(&[
            "add",
            "--related",
            "task-001",
            "Write tests 1h fri",
            "-d",
            "All of them",
            "--json",
        ])
        .json();
    assert_eq!(task["short_id"], "task-002");
    assert_eq!(task["description"], "All of them");
    let first = s.api("GET", "/api/v2/tasks/task-001", None);
    assert_eq!(first["links"][0]["role"], "relates");
    assert_eq!(first["links"][0]["task"]["short_id"], "task-002");

    let post = &["add", "Post about it 1h sat", "--blocked-by", "task-001"][..];
    let out = s.slate(&[post, &["--related", "task-002"]].concat()).ok();
    let said = "\nRelated to task-002 Write tests\nBlocked by task-001 Ship v1\n";
    assert!(out.ends_with(said), "{out}");
    // A task that isn't there fails before anything is made.
    let run = s.slate(&["add", "Lost 1h sat", "--related", "task-099"]);
    assert_eq!(run.stderr(), "slate: no task task-099\n");
    assert_eq!(s.slate(&["ls", "-q", "Lost"]).ok(), "No tasks or notes.\n");
}

#[test]
fn an_old_parent_makes_a_related_task() {
    let s = seed();
    s.slate(&["add", "Ship v1 2h fri @Home"]).ok();
    let task = &["add", "Write tests 1h fri", "--parent", "task-001"];
    let out = s.slate(task).ok();
    assert!(out.ends_with("\nRelated to task-001 Ship v1\n"), "{out}");
    let task = s.api("GET", "/api/v2/tasks/task-002", None);
    let first = s.api("GET", "/api/v2/tasks/task-001", None);
    assert!(task["parent_id"].is_null(), "{task}");
    assert_eq!(task["links"][0]["role"], "relates");
    // It goes where a subtask did.
    assert!(!task["topic_id"].is_null(), "{task}");
    assert_eq!(task["topic_id"], first["topic_id"]);
    assert!(!s.slate(&["add", "--help"]).ok().contains("--parent"));
}

#[test]
fn reads_the_line_from_stdin() {
    let s = seed();
    let run = s.slate_with(
        &["add", "--json"],
        &[("SLATE_TOKEN", common::TOKEN)],
        Some("Water plants !low 10m tomorrow\n"),
    );
    let task = run.json();
    assert_eq!(task["title"], "Water plants");
    assert_eq!(task["priority"], 4);
    assert!(task["do_on"].is_string());
}

#[test]
fn needs_a_title() {
    let s = seed();
    let run = s.slate(&["add", "!high #errand"]);
    assert_eq!(run.code(), 1);
    assert!(run.stderr().contains("needs a title"), "{}", run.stderr());
}

#[test]
fn adds_and_lists_notes() {
    let s = seed();
    let note = s
        .slate(&[
            "add",
            "Paint colours #errand @home",
            "--note",
            "-d",
            "https://example.com/paint",
            "--json",
        ])
        .json();
    assert!(note["status"].is_null(), "that's what makes it a note");
    assert_eq!(note["topic_id"], "home");
    s.slate(&["add", "Fix the gate 1h today"]).ok();

    let tasks = s.slate(&["ls", "--tasks", "--json"]).json();
    let titles: Vec<_> = tasks["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| &t["title"])
        .collect();
    assert_eq!(titles, ["Fix the gate"], "--tasks leaves notes out");
    let notes = s.slate(&["ls", "--notes"]).ok();
    assert!(notes.contains("Paint colours"), "{notes}");
    assert!(!notes.contains("Fix the gate"), "{notes}");

    let out = s.slate(&["add", "Read 24h fri !high @home", "--note"]).ok();
    assert!(out.starts_with("Added note"), "{out}");
    assert!(
        out.contains("Read 24h fri !high  @Home"),
        "a note keeps its words: {out}"
    );
    let run = s.slate(&["add", "Read", "--note", "-e", "1h"]);
    assert_eq!(run.code(), 2, "clap turns away an estimate on a note");
    let empty = Server::new().slate(&["ls", "--notes"]).ok();
    assert!(empty.contains("No notes."), "{empty}");
}

#[test]
fn add_and_edit_a_time_of_day() {
    let s = Server::new();
    let t = s
        .slate(&[
            "add",
            "Call the dentist",
            "-e",
            "10m",
            "--at",
            "3pm",
            "--json",
        ])
        .json();
    assert_eq!(t["do_at"], "15:00");
    assert!(t["do_on"].is_string(), "a time alone means today");
    let id = t["key"].as_str().unwrap_or("task-001").to_owned();
    let out = s.slate(&["show", &id]).ok();
    assert!(out.contains("at 15:00"), "{out}");

    let t = s.slate(&["edit", &id, "--at", "9:30", "--json"]).json();
    assert_eq!(t["do_at"], "09:30");
    let t = s.slate(&["edit", &id, "--at", "none", "--json"]).json();
    assert!(t["do_at"].is_null());
    assert_eq!(s.slate(&["edit", &id, "--at", "later"]).code(), 1);
}

#[test]
fn new_labels_come_with_the_task_or_not_at_all() {
    let s = seed();
    s.slate(&["add", "Ship v1 1h fri"]).ok();
    // The task fails (it can have 50 labels), so none is made.
    let many: String = (0..51).map(|n| format!(" #typo{n}")).collect();
    let run = s.slate(&["add", &format!("An idea 1h fri{many}")]);
    assert_eq!(run.code(), 1, "{}", run.stderr());
    let labels = s.api("GET", "/api/v2/labels", None).to_string();
    assert!(!labels.contains("typo"), "{labels}");

    let run = s.slate(&["add", "Fix the gate 1h today #fence #errand"]);
    let out = run.ok();
    assert!(out.contains("#fence"), "{out}");
    assert_eq!(run.stderr(), "Made the new label #fence\n");
    // The same title again is made, as with no new labels.
    s.slate(&["add", "Fix the gate 1h today #gate"]).ok();
}

#[test]
fn a_task_needs_a_plan() {
    let s = seed();
    for args in [
        &["add", "Sort the shed"][..],
        &["add", "Sort the shed", "-e", "1h"],
        &["add", "Sort the shed fri"],
    ] {
        let run = s.slate(args);
        assert_eq!(run.code(), 1, "{args:?}");
        assert_eq!(
            run.stderr(),
            "slate: a task needs an estimate and a day: add 45m fri to the line, \
             or -e 45m --on fri (--note saves it as a note instead)\n"
        );
    }
    let run = s.slate(&["add", "Sort the shed", "--json"]);
    assert!(run.stderr().contains("\"needs_plan\""), "{}", run.stderr());
    assert_eq!(
        s.slate(&["ls", "--all"]).ok(),
        "No tasks or notes.\n",
        "none was made"
    );

    // Closed work needs none.
    s.slate(&["add", "Swept the path", "--status", "done"]).ok();
    s.slate(&["add", "Sort the shed", "-e", "1h", "--on", "sat"])
        .ok();
}

#[test]
fn a_line_can_name_a_space() {
    let s = seed();
    let task = s
        .slate(&["add", "Call mum 20m today @life", "--json"])
        .json();
    assert_eq!(task["spaces"], json!(["life"]));
    assert_eq!(task["title"], "Call mum");
}
