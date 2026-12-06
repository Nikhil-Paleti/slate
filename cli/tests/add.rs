mod common;

use common::Server;
use serde_json::json;

fn seed() -> Server {
    let s = Server::with_spaces();
    s.api(
        "POST",
        "/api/labels",
        Some(json!({"id": "errand", "space_id": "p", "name": "errand", "color": "#ff0000"})),
    );
    s.api(
        "POST",
        "/api/projects",
        Some(json!({"id": "home", "space_id": "p", "name": "Home"})),
    );
    s
}

#[test]
fn adds_from_a_quick_add_line() {
    let s = seed();
    let issue = s
        .slate(&[
            "add",
            "-s",
            "per",
            "Renew car registration !high #errand #car 2030-01-04 @home",
            "--json",
        ])
        .json();
    assert_eq!(issue["identifier"], "PER-1");
    assert_eq!(issue["title"], "Renew car registration");
    assert_eq!(issue["priority"], 2);
    assert_eq!(issue["project_id"], "home");
    assert_eq!(issue["due"], "2030-01-04");
    assert_eq!(issue["status"], "todo");
    let labels = issue["labels"].as_array().unwrap();
    assert_eq!(labels[0], "errand");
    let made = s.api(
        "GET",
        &format!("/api/labels/{}", labels[1].as_str().unwrap()),
        None,
    );
    assert_eq!(made["name"], "car");
    assert_eq!(made["space_id"], "p");
}

#[test]
fn text_output_and_flags() {
    let s = seed();
    s.slate(&["use", "PER"]).ok();
    let out = s
        .slate(&[
            "add",
            "Call",
            "the",
            "bank",
            "-p",
            "urgent",
            "-l",
            "errand",
            "--project",
            "home",
            "--status",
            "started",
        ])
        .ok();
    assert_eq!(
        out,
        "Added PER-1  ◐ In progress  Urgent  Call the bank  #errand @Home\n"
    );
    let issue = s.api("GET", "/api/issues/PER-1", None);
    assert_eq!(issue["description"], "");
}

#[test]
fn sub_issues_take_the_parents_space() {
    let s = seed();
    s.slate(&["add", "-s", "work", "Ship v1"]).ok();
    let issue = s
        .slate(&[
            "add",
            "--parent",
            "WRK-1",
            "Write tests",
            "-d",
            "All of them",
            "--json",
        ])
        .json();
    assert_eq!(issue["identifier"], "WRK-2");
    assert_eq!(issue["description"], "All of them");
    let parent = s.api("GET", "/api/issues/WRK-1", None);
    assert_eq!(parent["children"][0]["identifier"], "WRK-2");
}

#[test]
fn reads_the_line_from_stdin() {
    let s = seed();
    let run = s.slate_with(
        &["add", "-s", "PER", "--json"],
        &[("SLATE_TOKEN", common::TOKEN)],
        Some("Water plants !low tomorrow\n"),
    );
    let issue = run.json();
    assert_eq!(issue["title"], "Water plants");
    assert_eq!(issue["priority"], 4);
    assert!(issue["due"].is_string());
}

#[test]
fn needs_a_space_and_a_title() {
    let s = seed();
    let run = s.slate(&["add", "Something"]);
    assert_eq!(run.code(), 1);
    assert!(run.stderr().contains("which space?"), "{}", run.stderr());
    let run = s.slate(&["add", "-s", "PER", "!high #errand"]);
    assert_eq!(run.code(), 1);
    assert!(run.stderr().contains("needs a title"), "{}", run.stderr());
}
