mod common;

use common::Server;
use serde_json::json;

fn seed() -> Server {
    let s = Server::new();
    s.space("life", "Life");
    s.api(
        "POST",
        "/api/labels",
        Some(json!({"id": "errand", "name": "errand", "color": "#ff0000"})),
    );
    s.api(
        "POST",
        "/api/projects",
        Some(json!({"id": "home", "space_id": "p", "name": "Home", "areas": ["life"]})),
    );
    s
}

#[test]
fn adds_from_a_quick_add_line() {
    let s = seed();
    let task = s
        .slate(&[
            "add",
            "Renew car registration !high #errand #car 2030-01-04 @home",
            "--json",
        ])
        .json();
    assert_eq!(task["identifier"], "PER-1");
    assert_eq!(task["title"], "Renew car registration");
    assert_eq!(task["priority"], 2);
    assert_eq!(task["project_id"], "home");
    assert_eq!(task["due"], "2030-01-04");
    assert_eq!(task["status"], "backlog", "no estimate, so not Todo");
    let labels = task["labels"].as_array().unwrap();
    assert_eq!(labels[0], "errand");
    let made = s.api(
        "GET",
        &format!("/api/labels/{}", labels[1].as_str().unwrap()),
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
            "--status", "started", "-e", "20m",
        ])
        .ok();
    assert_eq!(
        out,
        "Added PER-1  ◐ In progress  Urgent  Call the bank  #errand @Home ~20m\n"
    );
    let task = s.api("GET", "/api/tasks/PER-1", None);
    assert_eq!(task["description"], "");
}

#[test]
fn subtasks_take_sit_under_their_parent() {
    let s = seed();
    s.slate(&["add", "Ship v1"]).ok();
    let task = s
        .slate(&[
            "add",
            "--parent",
            "PER-1",
            "Write tests",
            "-d",
            "All of them",
            "--json",
        ])
        .json();
    assert_eq!(task["identifier"], "PER-2");
    assert_eq!(task["description"], "All of them");
    let parent = s.api("GET", "/api/tasks/PER-1", None);
    assert_eq!(parent["children"][0]["identifier"], "PER-2");
}

#[test]
fn reads_the_line_from_stdin() {
    let s = seed();
    let run = s.slate_with(
        &["add", "--json"],
        &[("SLATE_TOKEN", common::TOKEN)],
        Some("Water plants !low tomorrow\n"),
    );
    let task = run.json();
    assert_eq!(task["title"], "Water plants");
    assert_eq!(task["priority"], 4);
    assert!(task["due"].is_string());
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
    assert_eq!(note["kind"], "note");
    assert_eq!(note["status"], "todo");
    assert_eq!(note["project_id"], "home");
    s.slate(&["add", "Fix the gate"]).ok();

    let tasks = s.slate(&["ls", "--json"]).json();
    let titles: Vec<_> = tasks["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| &t["title"])
        .collect();
    assert_eq!(titles, ["Fix the gate"], "notes stay out of task lists");
    let notes = s.slate(&["ls", "--notes"]).ok();
    assert!(notes.contains("Paint colours"), "{notes}");
    assert!(!notes.contains("Fix the gate"), "{notes}");

    let run = s.slate(&["add", "Read !high", "--note"]);
    assert_eq!(run.code(), 1);
    assert!(run.stderr().contains("no priority"), "{}", run.stderr());
    let run = s.slate(&["add", "Read", "--note", "-e", "1h"]);
    assert_eq!(run.code(), 2, "clap turns away an estimate on a note");
    let run = s.slate(&["add", "Loose idea", "--note"]);
    assert_eq!(run.code(), 1);
    assert!(
        run.stderr().contains("needs a topic or an area"),
        "{}",
        run.stderr()
    );
    let empty = Server::new().slate(&["ls", "--notes"]).ok();
    assert!(empty.contains("No notes."), "{empty}");
}

#[test]
fn add_and_edit_a_time_of_day() {
    let s = Server::new();
    let t = s
        .slate(&["add", "Call the dentist", "--at", "3pm", "--json"])
        .json();
    assert_eq!(t["do_at"], "15:00");
    assert!(t["do_on"].is_string(), "a time alone means today");
    let id = t["key"].as_str().unwrap_or("PER-1").to_owned();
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
    // The task fails (a note needs a home), so the label isn't made.
    let run = s.slate(&["add", "--note", "An idea #typo"]);
    assert_eq!(run.code(), 1, "{}", run.stderr());
    let labels = s.api("GET", "/api/labels", None).to_string();
    assert!(!labels.contains("typo"), "{labels}");

    let run = s.slate(&["add", "Fix the gate #fence #errand"]);
    let out = run.ok();
    assert!(out.contains("#fence"), "{out}");
    assert_eq!(run.stderr(), "Made the new label #fence\n");
    // The same title again is made, as with no new labels.
    s.slate(&["add", "Fix the gate #gate"]).ok();
}
