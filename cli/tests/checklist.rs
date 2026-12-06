mod common;

use common::Server;
use serde_json::json;

#[test]
fn add_tick_move_and_remove_items() {
    let s = Server::with_spaces();
    s.api(
        "POST",
        "/api/issues",
        Some(json!({"id": "shop", "space_id": "p", "title": "Groceries"})),
    );

    let out = s.slate(&["checklist", "per-1"]).ok();
    assert_eq!(
        out,
        "PER-1  Groceries\nNo checklist yet: slate check add PER-1 <items>\n"
    );

    let out = s
        .slate(&["check", "add", "PER-1", "Eggs", " Oat milk ", "Bread"])
        .ok();
    assert_eq!(
        out,
        "PER-1  Groceries\nChecklist 0/3\n  1 ○ Eggs\n  2 ○ Oat milk\n  3 ○ Bread\n"
    );

    let out = s.slate(&["check", "done", "PER-1", "1", "milk"]).ok();
    assert!(
        out.contains("Checklist 2/3\n  1 ✓ Eggs\n  2 ✓ Oat milk\n"),
        "{out}"
    );
    let out = s.slate(&["check", "undo", "PER-1", "eggs"]).ok();
    assert!(out.contains("  1 ○ Eggs"), "{out}");

    let out = s.slate(&["check", "mv", "PER-1", "bread", "1"]).ok();
    assert!(
        out.contains("  1 ○ Bread\n  2 ○ Eggs\n  3 ✓ Oat milk"),
        "{out}"
    );
    let out = s.slate(&["check", "edit", "PER-1", "3", "Whole milk"]).ok();
    assert!(out.contains("  3 ✓ Whole milk"), "{out}");
    let out = s.slate(&["check", "rm", "PER-1", "2"]).ok();
    assert!(
        out.contains("Checklist 1/2\n  1 ○ Bread\n  2 ✓ Whole milk"),
        "{out}"
    );

    let ls = s.slate(&["ls", "-s", "PER"]).ok();
    assert!(ls.contains("Groceries  ☑1/2"), "{ls}");
    let show = s.slate(&["show", "PER-1"]).ok();
    assert!(show.contains("Checklist 1/2"), "{show}");

    let json = s.slate(&["checklist", "PER-1", "--json"]).json();
    assert_eq!(json["issue"], "PER-1");
    assert_eq!(json["items"][1]["n"], 2);
    assert_eq!(json["items"][1]["text"], "Whole milk");
    assert_eq!(json["items"][1]["done"], true);
}

#[test]
fn a_typo_changes_nothing() {
    let s = Server::with_spaces();
    s.api(
        "POST",
        "/api/issues",
        Some(json!({"id": "shop", "space_id": "p", "title": "Groceries"})),
    );
    s.slate(&["check", "add", "PER-1", "Eggs", "Egg cups"]).ok();
    let run = s.slate(&["check", "done", "PER-1", "1", "9"]);
    assert_eq!(run.code(), 1);
    assert!(run.stderr().contains("no item 9"), "{}", run.stderr());
    let run = s.slate(&["check", "done", "PER-1", "egg"]);
    assert!(run.stderr().contains("more than one"), "{}", run.stderr());
    let json = s.slate(&["checklist", "PER-1", "--json"]).json();
    assert_eq!(json["items"][0]["done"], false, "item 1 wasn't ticked");
    let run = s.slate(&["check", "add", "PER-9", "x"]);
    assert_eq!(run.stderr(), "slate: no issue PER-9\n");
}
