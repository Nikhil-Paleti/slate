mod common;

use common::Server;
use serde_json::json;

#[test]
fn adds_and_edits_estimates_and_do_on() {
    let s = Server::new();
    let task = s
        .slate(&["add", "Pay rent", "-e", "1h30", "--on", "today", "--json"])
        .json();
    assert_eq!(task["estimate"], 90);
    assert!(task["do_on"].is_string());

    let task = s.slate(&["est", "task-001", "45m", "--json"]).json();
    assert_eq!(task["tasks"][0]["estimate"], 45);
    let run = s.slate(&["edit", "task-001", "--est", "none"]);
    assert_eq!(run.code(), 1, "a planned task keeps its plan");
    assert!(
        run.stderr().contains("needs an estimate: give it -e 45m"),
        "{}",
        run.stderr()
    );

    let task = s.slate(&["start", "task-001", "-e", "2h", "--json"]).json();
    assert_eq!(task["tasks"][0]["status"], "in_progress");
    assert_eq!(task["tasks"][0]["estimate"], 120);
}

#[test]
fn estimates_are_in_hours_and_minutes() {
    let s = Server::new();
    for text in ["2d", "soon"] {
        let run = s.slate(&["add", "Move house", "-e", text]);
        assert_eq!(run.code(), 1);
        assert_eq!(
            run.stderr(),
            format!("slate: can't read the estimate {text:?}; try 45m, 2h, 1h30 or 1.5h\n")
        );
    }
}

#[test]
fn today_and_what_is_late() {
    let s = Server::new();
    assert_eq!(s.slate(&["today"]).ok(), "Nothing left for today.\n");
    let now = jiff::ZonedDateTime::now().date();
    let yesterday = now.yesterday().unwrap().to_string();
    s.slate(&["add", "Call the bank", "-e", "15m", "--on", "today"])
        .ok();
    s.slate(&["add", "Plan the trip", "-e", "1h", "--on", "2099-01-01"])
        .ok();
    s.task(json!({"title": "Fix the tap", "estimate": 60, "do_on": yesterday}));
    s.unplanned(json!({"title": "Pay rent", "due": now.to_string()}));
    s.unplanned(json!({"title": "Clean the garage"}));

    assert_eq!(
        s.slate(&["today"]).ok(),
        "Late 1\n  \
         task-003  ○ Todo  ·  Fix the tap  ~1h yesterday\n\
         \n\
         Today 1\n  \
         task-001  ○ Todo  ·  Call the bank  ~15m today\n\
         \n\
         Due 1\n  \
         task-004  ◌ Backlog  ·  Pay rent  no plan due today\n\
         \n\
         1h15 planned\n\
         \n\
         2 open tasks have no estimate or day: slate ls --needs-plan\n"
    );

    let found = s.slate(&["today", "--json"]).json();
    assert_eq!(found["minutes"], 75);
    assert_eq!(found["needs_plan"], 2);
    for (group, title) in [
        ("late", "Fix the tap"),
        ("today", "Call the bank"),
        ("due", "Pay rent"),
    ] {
        assert_eq!(found[group].as_array().unwrap().len(), 1, "{found}");
        assert_eq!(found[group][0]["title"], title);
    }

    let out = s.slate(&["ls", "--on", "today"]).ok();
    assert!(!out.contains("Plan the trip"), "{out}");
}
