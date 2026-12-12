mod common;

use common::Server;

#[test]
fn adds_and_edits_estimates_and_do_on() {
    let s = Server::with_spaces();
    let task = s
        .slate(&[
            "add", "-s", "per", "Pay rent", "-e", "1h30", "--on", "today", "--json",
        ])
        .json();
    assert_eq!(task["estimate"], 90);
    assert!(task["do_on"].is_string());

    let task = s.slate(&["est", "PER-1", "45m", "--json"]).json();
    assert_eq!(task["tasks"][0]["estimate"], 45);
    let run = s.slate(&["edit", "PER-1", "--est", "none"]);
    assert_eq!(run.code(), 1, "Todo needs an estimate");
    let task = s
        .slate(&[
            "edit", "PER-1", "--status", "backlog", "--est", "none", "--on", "none", "--json",
        ])
        .json();
    assert!(task["estimate"].is_null());
    assert!(task["do_on"].is_null());

    let task = s.slate(&["start", "PER-1", "-e", "2h", "--json"]).json();
    assert_eq!(task["tasks"][0]["status"], "in_progress");
    assert_eq!(task["tasks"][0]["estimate"], 120);
}

#[test]
fn refuses_days_until_the_space_knows_its_day() {
    let s = Server::with_spaces();
    let run = s.slate(&["add", "-s", "per", "Move house", "-e", "2d"]);
    assert_eq!(run.code(), 1);
    assert!(
        run.stderr().contains("no day length yet"),
        "{}",
        run.stderr()
    );
    let run = s.slate(&["add", "-s", "per", "Move house", "-e", "soon"]);
    assert_eq!(run.code(), 1);

    s.api(
        "PATCH",
        "/api/spaces/p",
        Some(serde_json::json!({"day_min": 360})),
    );
    let task = s
        .slate(&["add", "-s", "per", "Move house", "-e", "2d", "--json"])
        .json();
    assert_eq!(task["estimate"], 720, "two of his 6h days");
    let task = s.slate(&["est", "PER-1", "1d", "--json"]).json();
    assert_eq!(task["tasks"][0]["estimate"], 360);
}

#[test]
fn shows_today_and_unestimated() {
    let s = Server::with_spaces();
    s.slate(&[
        "add",
        "-s",
        "per",
        "Call the bank",
        "-e",
        "15m",
        "--on",
        "today",
    ])
    .ok();
    s.slate(&["add", "-s", "per", "Clean the garage", "--on", "today"])
        .ok();
    s.slate(&["add", "-s", "per", "Plan the trip", "--on", "2099-01-01"])
        .ok();

    let out = s.slate(&["today"]).ok();
    assert!(
        out.contains("Call the bank") && out.contains("~15m"),
        "{out}"
    );
    assert!(out.contains("Clean the garage"), "{out}");
    assert!(!out.contains("Plan the trip"), "{out}");
    assert!(out.contains("15m planned, 1 without an estimate"), "{out}");

    let found = s.slate(&["today", "--json"]).json();
    assert_eq!(found["estimated_minutes"], 15);

    let out = s.slate(&["ls", "--unestimated"]).ok();
    assert!(!out.contains("Call the bank"), "{out}");
    assert!(out.contains("Plan the trip"), "{out}");
    let out = s.slate(&["ls", "--on", "today"]).ok();
    assert!(!out.contains("Plan the trip"), "{out}");
}
