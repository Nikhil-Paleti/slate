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

#[test]
fn a_task_over_several_days() {
    let s = Server::new();
    let now = jiff::ZonedDateTime::now().date();
    let day = |n: i64| {
        now.checked_add(jiff::Span::new().days(n))
            .unwrap()
            .to_string()
    };
    let days = |t: &serde_json::Value| (t["do_on"].clone(), t["do_until"].clone());
    let shed = s
        .slate(&["add", "Paint the shed 6h today-tomorrow", "--json"])
        .json();
    assert_eq!(days(&shed), (json!(day(0)), json!(day(1))));
    let out = s.slate(&["today"]).ok();
    assert!(
        out.contains("Paint the shed  ~6h today to tomorrow\n"),
        "{out}"
    );
    assert!(out.contains("3h planned"), "{out}");

    let edit = |args: &[&str]| {
        let args = [&["edit", "task-001"], args, &["--json"]].concat();
        days(&s.slate(&args).json())
    };
    let (on, until) = (day(3), day(5));
    // Its first day alone moves the last along.
    assert_eq!(edit(&["--on", &on]), (json!(on), json!(day(4))));
    assert_eq!(edit(&["--until", &until]), (json!(on), json!(until)));
    assert_eq!(edit(&["--until", "none"]), (json!(on), json!(null)));
    let run = s.slate(&["edit", "task-001", "--until", "today"]);
    assert_eq!(run.code(), 1);
    assert!(
        run.stderr().contains("before the first"),
        "{}",
        run.stderr()
    );

    let add = ["add", "Dig the beds", "-e", "4h", "--on", &on, "--json"];
    let beds = s.slate(&[&add[..], &["--until", &until]].concat()).json();
    assert_eq!(days(&beds), (json!(on), json!(until)));
}

#[test]
fn a_task_that_repeats() {
    let s = Server::new();
    let now = jiff::ZonedDateTime::now().date();
    let run = |args: &[&str]| s.slate(&[args, &["--json"]].concat()).json();
    let monthly = json!({"every": "month", "day": now.day()});

    let bills = run(&["add", "Pay the bills 45m every month"]);
    assert_eq!(bills["title"], "Pay the bills");
    assert_eq!(bills["repeats"], monthly);
    assert_eq!(bills["do_on"], json!(now.to_string()));
    // Typed or as a flag, it starts on the first of its days.
    let trash = run(&["add", "Trash", "-e", "10m", "--repeat", "every tue"]);
    assert_eq!(trash["repeats"], json!({"every": "week", "days": [2]}));
    let tuesday = trash["do_on"]
        .as_str()
        .unwrap()
        .parse::<jiff::civil::Date>();
    assert_eq!(tuesday.unwrap().weekday(), jiff::civil::Weekday::Tuesday);
    run(&["add", "Once 5m today"]);

    let out = s.slate(&["ls", "--repeating"]).ok();
    assert!(out.contains("every Tuesday"), "{out}");
    assert!(
        out.contains("Pay the bills") && !out.contains("Once"),
        "{out}"
    );
    assert!(
        s.slate(&["show", "task-002"])
            .ok()
            .contains("every Tuesday")
    );

    let next = trash["next_on"].clone();
    let skipped = run(&["skip", "task-002"]);
    assert_eq!(skipped["tasks"][0]["do_on"], next);
    let out = s.slate(&["done", "task-002"]).ok();
    assert!(out.contains(" back "), "{out}");
    assert!(out.contains("archived"), "{out}");

    let edit = run(&["edit", "task-001", "--repeat", "every day"]);
    assert_eq!(edit["repeats"]["days"].as_array().unwrap().len(), 7);
    let edit = run(&["edit", "task-001", "--repeat", "monthly"]);
    assert_eq!(edit["repeats"], monthly);
    let edit = run(&["edit", "task-001", "--repeat", "never"]);
    assert_eq!(edit["repeats"], json!(null));
    assert_eq!(s.slate(&["skip", "task-001"]).code(), 1);
    let odd = s.slate(&["edit", "task-001", "--repeat", "3x a week"]);
    assert!(odd.stderr().contains("every tue"), "{}", odd.stderr());
}
