mod common;

use common::Server;
use serde_json::json;

#[test]
fn notes_from_the_terminal() {
    let s = Server::new();
    s.space("life", "Life");
    s.api(
        "POST",
        "/api/v2/topics",
        Some(json!({"id": "launch", "name": "Launch", "spaces": ["life"]})),
    );

    let out = s.slate(&["notes", "-t", "launch"]).ok();
    assert_eq!(
        out,
        "Launch\nNo notes yet: slate note add -t \"Launch\" <notes>\n"
    );

    let out = s
        .slate(&[
            "note",
            "add",
            "-t",
            "laun",
            "Brand kit",
            "--url",
            "https://example.com/kit",
        ])
        .ok();
    assert_eq!(
        out,
        "Launch\nNotes 1\n  task-001 Brand kit  https://example.com/kit\n"
    );
    let out = s
        .slate(&["note", "add", "-t", "Launch", "Press list", " Venue "])
        .ok();
    assert!(
        out.contains("  task-002 Press list\n  task-003 Venue\n"),
        "{out}"
    );

    let run = s.slate(&[
        "note",
        "add",
        "-t",
        "Launch",
        "a",
        "b",
        "--url",
        "https://x.dev",
    ]);
    assert_eq!(run.stderr(), "slate: --url goes with one note at a time\n");

    // A note is a task with no status: the task commands work on it.
    s.slate(&["archive", "task-002"]).ok();
    let out = s.slate(&["notes", "-t", "launch"]).ok();
    assert!(
        out.contains("Notes 2") && !out.contains("Press list"),
        "{out}"
    );

    // Notes aren't tasks.
    let ls = s.slate(&["ls"]).ok();
    assert!(!ls.contains("Brand kit"), "{ls}");

    s.slate(&["space", "add", "Blender"]).ok();
    s.slate(&["note", "add", "-s", "blend", "Donut tutorial"])
        .ok();
    let json = s.slate(&["notes", "-s", "Blender", "--json"]).json();
    assert_eq!(json["space"], "Blender");
    assert_eq!(json["notes"][0]["short_id"], "task-004");
    assert_eq!(json["notes"][0]["title"], "Donut tutorial");
}

#[test]
fn show_has_the_notes() {
    let s = Server::new();
    s.space("life", "Life");
    s.slate(&[
        "topic",
        "add",
        "Launch",
        "-s",
        "life",
        "-d",
        "Ship the **site**.\n\nThen tell people.",
    ])
    .ok();
    let out = s.slate(&["topic", "show", "launch"]).ok();
    assert_eq!(
        out,
        "Launch  active  no tasks\n\nShip the **site**.\n\nThen tell people.\n"
    );
    s.slate(&["note", "add", "-t", "launch", "Brand kit"]).ok();
    let out = s.slate(&["topic", "show", "launch"]).ok();
    assert!(
        out.ends_with("Then tell people.\n\nNotes 1\n  task-001 Brand kit\n"),
        "{out}"
    );
    let json = s.slate(&["topic", "show", "launch", "--json"]).json();
    assert_eq!(json["note_list"][0]["title"], "Brand kit");

    let blender = s
        .slate(&[
            "space",
            "add",
            "Blender",
            "--why",
            "Make short films",
            "--json",
        ])
        .json();
    s.api(
        "PATCH",
        &format!("/api/v2/spaces/{}", blender["id"].as_str().unwrap()),
        Some(json!({"notes": "Start with the donut."})),
    );
    s.slate(&["note", "add", "-s", "blender", "Donut tutorial"])
        .ok();
    let out = s.slate(&["space", "show", "blender"]).ok();
    assert!(
        out.contains("Make short films\n\nStart with the donut.\n\n"),
        "{out}"
    );
    assert!(
        out.contains("0m in all\n\nNotes 1\n  task-002 Donut tutorial\n"),
        "{out}"
    );
}

#[test]
fn an_space_has_its_topics_notes_too() {
    let s = Server::new();
    s.space("home", "Home");
    s.space("garden", "Garden");
    s.slate(&["topic", "add", "Shed", "-s", "home", "-s", "garden"])
        .ok();
    s.slate(&["note", "add", "-s", "garden", "Seed list"]).ok();
    s.slate(&["note", "add", "-t", "shed", "Roof plan"]).ok();
    let out = s.slate(&["notes", "-s", "garden"]).ok();
    assert_eq!(
        out,
        "Garden\nNotes 2\n  task-002 Roof plan  in Shed\n  task-001 Seed list\n"
    );
    let out = s.slate(&["space", "show", "home"]).ok();
    assert!(
        out.contains("Notes 1\n  task-002 Roof plan  in Shed\n"),
        "{out}"
    );
}
