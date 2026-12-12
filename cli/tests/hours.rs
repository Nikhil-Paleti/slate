mod common;

use common::Server;
use serde_json::json;

#[test]
fn hours_start_empty_and_are_his_to_set() {
    let s = Server::with_spaces();
    let out = s.slate(&["hours"]).ok();
    assert!(out.contains("WRK") && out.contains("-"), "{out}");
    let spaces = s.slate(&["hours", "--json"]).json();
    assert!(spaces["spaces"][0]["weekly_min"].is_null(), "no default");

    let space = s
        .slate(&["hours", "WRK", "--week", "40h", "--day", "8h", "--json"])
        .json();
    assert_eq!(space["weekly_min"], 2400);
    assert_eq!(space["day_min"], 480);
    let out = s.slate(&["hours", "per", "--week", "0"]).ok();
    assert_eq!(out, "Personal (PER): 0m a week, a day is -\n");
    let space = s.slate(&["hours", "WRK", "--day", "none", "--json"]).json();
    assert!(space["day_min"].is_null());

    let run = s.slate(&["hours", "--week", "40h"]);
    assert_eq!(run.code(), 1, "needs a space");
}

#[test]
fn a_week_against_his_hours() {
    let s = Server::with_spaces();
    let out = s.slate(&["week", "-s", "WRK"]).ok();
    assert!(out.contains("no hours set"), "{out}");

    s.slate(&["hours", "WRK", "--week", "2h"]).ok();
    s.slate(&[
        "add",
        "-s",
        "wrk",
        "Write the kernel",
        "-e",
        "3h",
        "--on",
        "today",
    ])
    .ok();
    s.slate(&["add", "-s", "wrk", "Read the paper", "--on", "today"])
        .ok();
    let out = s.slate(&["week", "-s", "WRK"]).ok();
    assert!(out.contains("2h a week"), "{out}");
    assert!(out.contains("planned 3h  (tasks 3h, habits 0m"), "{out}");
    assert!(out.contains("over by 1h"), "{out}");
    assert!(out.contains("1 planned task with no estimate"), "{out}");
    let week = s.slate(&["week", "-s", "WRK", "--json"]).json();
    assert_eq!(week["spaces"][0]["over_minutes"], 60);
}

#[test]
fn habit_minutes_and_interest_budgets() {
    let s = Server::with_spaces();
    s.api(
        "POST",
        "/api/habits",
        Some(json!({"id": "h", "space_id": "w", "name": "Build a kernel"})),
    );
    let out = s.slate(&["habit", "minutes", "build", "1h30"]).ok();
    assert_eq!(out, "Build a kernel takes 1h30 a session\n");
    assert_eq!(s.api("GET", "/api/habits/h", None)["minutes"], 90);

    s.slate(&["interest", "add", "Kernels", "--active"]).ok();
    let out = s.slate(&["interest", "budget", "kern", "WRK", "4h"]).ok();
    assert_eq!(out, "Kernels: 4h WRK a week\n");
    s.slate(&["interest", "budget", "kern", "per", "1h"]).ok();
    let out = s.slate(&["interest", "budget", "kern", "WRK", "none"]).ok();
    assert_eq!(out, "Kernels: 1h PER a week\n");
}
