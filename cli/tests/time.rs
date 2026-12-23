mod common;

use common::Server;
use serde_json::json;

fn tasks(s: &Server) {
    s.task(json!({"id": "tax", "title": "Taxes"}));
    s.task(json!({"id": "car", "title": "Car service"}));
}

#[test]
fn add_list_fix_and_remove_entries() {
    let s = Server::new();
    tasks(&s);

    let out = s.slate(&["time", "ls", "task-001"]).ok();
    assert_eq!(
        out,
        "task-001  Taxes\nNo time yet: slate time add task-001 30m\n"
    );

    s.slate(&["time", "add", "task-001", "1h30m", "-m", "forms"])
        .ok();
    s.slate(&[
        "time",
        "add",
        "task-001",
        "--start",
        "9:00",
        "--end",
        "9:45",
        "--on",
        "yesterday",
    ])
    .ok();

    let out = s.slate(&["time", "ls", "task-001"]).ok();
    assert!(out.starts_with("task-001  Taxes\nTime 2h 15m\n"), "{out}");
    assert!(out.contains("  1 "), "{out}");
    assert!(out.contains("1h 30m  forms"), "{out}");
    assert!(out.contains(" 09:00–09:45  45m"), "{out}");

    let json = s.slate(&["time", "ls", "task-001", "--json"]).json();
    assert_eq!(json["own_ms"], 8_100_000);
    assert_eq!(json["entries"][0]["n"], 1);
    assert_eq!(json["entries"][0]["note"], "forms");
    assert_eq!(json["entries"][1]["duration_ms"], 2_700_000);

    // Entry 2 is yesterday's: its start moves on its own day.
    s.slate(&[
        "time", "edit", "task-001", "2", "--start", "9:15", "-m", "call",
    ])
    .ok();
    let json = s.slate(&["time", "ls", "task-001", "--json"]).json();
    assert_eq!(json["entries"][1]["duration_ms"], 1_800_000);
    assert_eq!(json["entries"][1]["note"], "call");
    s.slate(&["time", "edit", "task-001", "1", "--duration", "1h"])
        .ok();
    let json = s.slate(&["time", "ls", "task-001", "--json"]).json();
    assert_eq!(json["entries"][0]["duration_ms"], 3_600_000);

    // Ending in the future is refused. Entry 1 began about 1h30m ago.
    let run = s.slate(&["time", "edit", "task-001", "1", "--duration", "20h"]);
    assert_eq!(run.code(), 1, "{}", run.stderr());

    let run = s.slate(&["time", "rm", "task-001", "3"]);
    assert_eq!(run.code(), 1);
    assert!(run.stderr().contains("no entry 3"), "{}", run.stderr());
    s.slate(&["time", "rm", "task-001", "2"]).ok();
    let json = s.slate(&["time", "ls", "task-001", "--json"]).json();
    assert_eq!(json["entries"].as_array().unwrap().len(), 1);
    assert_eq!(json["own_ms"], 3_600_000);

    // An end before the start runs into the next day. Yesterday keeps that
    // next day in the past, whatever the hour the test runs at.
    s.slate(&[
        "time",
        "edit",
        "task-001",
        "1",
        "--on",
        "yesterday",
        "--start",
        "23:59",
        "--end",
        "0:01",
    ])
    .ok();
    let json = s.slate(&["time", "ls", "task-001", "--json"]).json();
    assert_eq!(json["entries"][0]["duration_ms"], 120_000);

    let run = s.slate(&["time", "add", "task-001", "soon"]);
    assert_eq!(run.code(), 1);
}

#[test]
fn reports_add_up_by_task() {
    let s = Server::new();
    tasks(&s);
    // A fixed past day, so the test never straddles a day's end.
    let day = |task: &str, start: &str, end: &str| {
        s.slate(&[
            "time",
            "add",
            task,
            "--on",
            "2026-12-01",
            "--start",
            start,
            "--end",
            end,
        ])
        .ok();
    };
    day("task-001", "9:00", "9:30");
    day("task-002", "10:00", "11:00");
    day("task-001", "14:00", "14:15");

    let json = s
        .slate(&["time", "ls", "--on", "2026-12-01", "--json"])
        .json();
    assert_eq!(json["total_ms"], 6_300_000);
    assert_eq!(json["entries"].as_array().unwrap().len(), 3);

    let out = s.slate(&["time", "ls", "--on", "2026-12-01"]).ok();
    assert!(out.starts_with("Tue Dec 1: 1h 45m\n"), "{out}");
    let car = out.find("task-002  Car service  1h 00m").expect(&out);
    let tax = out.find("task-001  Taxes        45m").expect(&out);
    assert!(car < tax, "most time first: {out}");

    let json = s
        .slate(&[
            "time",
            "ls",
            "task-002",
            "--from",
            "2026-11-30",
            "--to",
            "2026-12-02",
            "--json",
        ])
        .json();
    assert_eq!(json["total_ms"], 3_600_000);

    let out = s.slate(&["time", "ls", "--on", "2026-01-02"]).ok();
    assert_eq!(out, "Fri Jan 2: no time tracked\n");

    // Two entries over the same half hour: each counts, the clock once.
    day("task-002", "10:30", "11:30");
    let out = s.slate(&["time", "ls", "--on", "2026-12-01"]).ok();
    assert!(
        out.starts_with("Tue Dec 1: 2h 45m · 2h 15m on the clock\n"),
        "{out}"
    );
}
