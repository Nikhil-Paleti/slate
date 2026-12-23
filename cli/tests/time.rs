mod common;

use common::Server;
use serde_json::json;

fn tasks(s: &Server) {
    s.api(
        "POST",
        "/api/tasks",
        Some(json!({"id": "tax", "space_id": "p", "title": "Taxes"})),
    );
    s.api(
        "POST",
        "/api/tasks",
        Some(json!({"id": "car", "space_id": "p", "title": "Car service"})),
    );
}

#[test]
fn old_timer_commands_say_what_to_use() {
    let s = Server::with_spaces();
    for args in [
        &["timer"][..],
        &["timer", "start", "PER-1", "-m", "receipts"],
        &["t", "PER-1", "--switch"],
        &["t"],
    ] {
        let run = s.slate(args);
        assert_eq!(run.code(), 1, "{args:?}");
        assert_eq!(
            run.stderr(),
            "slate: slate has no timers any more. When the work is done, add the time: \
             slate time add PER-12 1h30\n",
            "{args:?}"
        );
    }
    for args in [
        &["--json", "timer"][..],
        &["timer", "start", "PER-1", "--json"],
    ] {
        let run = s.slate(args);
        let e: serde_json::Value = serde_json::from_str(&run.stderr()).unwrap();
        assert_eq!(e["error"]["code"], "gone", "{args:?}");
    }
    let help = s.slate(&["--help"]).ok();
    assert!(!help.contains("timer"), "{help}");
}

#[test]
fn add_list_fix_and_remove_entries() {
    let s = Server::with_spaces();
    tasks(&s);

    let out = s.slate(&["time", "ls", "PER-1"]).ok();
    assert_eq!(out, "PER-1  Taxes\nNo time yet: slate time add PER-1 30m\n");

    s.slate(&["time", "add", "PER-1", "1h30m", "-m", "forms"])
        .ok();
    s.slate(&[
        "time",
        "add",
        "PER-1",
        "--start",
        "9:00",
        "--end",
        "9:45",
        "--on",
        "yesterday",
    ])
    .ok();

    let out = s.slate(&["time", "ls", "PER-1"]).ok();
    assert!(out.starts_with("PER-1  Taxes\nTime 2h 15m\n"), "{out}");
    assert!(out.contains("  1 "), "{out}");
    assert!(out.contains("1h 30m  forms"), "{out}");
    assert!(out.contains(" 09:00–09:45  45m"), "{out}");

    let json = s.slate(&["time", "ls", "PER-1", "--json"]).json();
    assert_eq!(json["own_ms"], 8_100_000);
    assert_eq!(json["entries"][0]["n"], 1);
    assert_eq!(json["entries"][0]["note"], "forms");
    assert_eq!(json["entries"][1]["duration_ms"], 2_700_000);

    // Entry 2 is yesterday's: its start moves on its own day.
    s.slate(&[
        "time", "edit", "PER-1", "2", "--start", "9:15", "-m", "call",
    ])
    .ok();
    let json = s.slate(&["time", "ls", "PER-1", "--json"]).json();
    assert_eq!(json["entries"][1]["duration_ms"], 1_800_000);
    assert_eq!(json["entries"][1]["note"], "call");
    s.slate(&["time", "edit", "PER-1", "1", "--duration", "1h"])
        .ok();
    let json = s.slate(&["time", "ls", "PER-1", "--json"]).json();
    assert_eq!(json["entries"][0]["duration_ms"], 3_600_000);

    // Ending in the future is refused. Entry 1 began about 1h30m ago.
    let run = s.slate(&["time", "edit", "PER-1", "1", "--duration", "20h"]);
    assert_eq!(run.code(), 1, "{}", run.stderr());

    let run = s.slate(&["time", "rm", "PER-1", "3"]);
    assert_eq!(run.code(), 1);
    assert!(run.stderr().contains("no entry 3"), "{}", run.stderr());
    s.slate(&["time", "rm", "PER-1", "2"]).ok();
    let json = s.slate(&["time", "ls", "PER-1", "--json"]).json();
    assert_eq!(json["entries"].as_array().unwrap().len(), 1);
    assert_eq!(json["own_ms"], 3_600_000);

    // An end before the start runs into the next day. Yesterday keeps that
    // next day in the past, whatever the hour the test runs at.
    s.slate(&[
        "time",
        "edit",
        "PER-1",
        "1",
        "--on",
        "yesterday",
        "--start",
        "23:59",
        "--end",
        "0:01",
    ])
    .ok();
    let json = s.slate(&["time", "ls", "PER-1", "--json"]).json();
    assert_eq!(json["entries"][0]["duration_ms"], 120_000);

    let run = s.slate(&["time", "add", "PER-1", "soon"]);
    assert_eq!(run.code(), 1);
}

#[test]
fn reports_add_up_by_task() {
    let s = Server::with_spaces();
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
    day("PER-1", "9:00", "9:30");
    day("PER-2", "10:00", "11:00");
    day("PER-1", "14:00", "14:15");

    let json = s
        .slate(&["time", "ls", "--on", "2026-12-01", "--json"])
        .json();
    assert_eq!(json["total_ms"], 6_300_000);
    assert_eq!(json["entries"].as_array().unwrap().len(), 3);

    let out = s.slate(&["time", "ls", "--on", "2026-12-01"]).ok();
    assert!(out.starts_with("Tue Dec 1: 1h 45m\n"), "{out}");
    let car = out.find("PER-2  Car service  1h 00m").expect(&out);
    let tax = out.find("PER-1  Taxes        45m").expect(&out);
    assert!(car < tax, "most time first: {out}");

    let json = s
        .slate(&[
            "time",
            "ls",
            "PER-2",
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
    day("PER-2", "10:30", "11:30");
    let out = s.slate(&["time", "ls", "--on", "2026-12-01"]).ok();
    assert!(
        out.starts_with("Tue Dec 1: 2h 45m · 2h 15m on the clock\n"),
        "{out}"
    );
}
