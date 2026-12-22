mod common;

use common::Server;
use serde_json::json;

#[test]
fn areas_from_the_terminal() {
    let s = Server::with_spaces();
    let out = s.slate(&["interests"]).ok();
    assert_eq!(out, "No areas. Add one: slate area add 'Rust'\n");

    let rl = s
        .slate(&[
            "area",
            "add",
            "RL",
            "--why",
            "Better policies at work",
            "--json",
        ])
        .json();
    assert_eq!(rl["state"], "someday");
    assert_eq!(rl["why"], "Better policies at work");
    let run = s.slate(&["area", "add", "rl"]);
    assert_eq!(run.stderr(), "slate: there's already an area \"rl\"\n");

    // A task under RL, with time on it.
    let id = rl["id"].as_str().unwrap();
    s.api(
        "POST",
        "/api/tasks",
        Some(json!({"id": "t", "space_id": "p", "title": "Train cartpole", "interest_id": id, "status": "todo", "estimate": 60})),
    );
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    s.api(
        "POST",
        "/api/tasks/t/time",
        Some(json!({"started_at": now - 90 * 60_000, "ended_at": now - 30 * 60_000})),
    );

    let out = s.slate(&["area", "start", "rl"]).ok();
    assert_eq!(out, "RL  active\n");
    let out = s.slate(&["interests"]).ok();
    assert_eq!(out, "RL  active  PER  1h 00m  PER-1 Train cartpole\n");

    let out = s.slate(&["area", "show", "rl"]).ok();
    assert!(
        out.starts_with("RL  active  PER\nBetter policies at work\n"),
        "{out}"
    );
    assert!(out.contains("Next   PER-1 Train cartpole"), "{out}");
    assert!(out.contains("1h 00m this week, 1h 00m in all"), "{out}");

    for name in ["Rust", "Kernels", "Bazel"] {
        s.slate(&["area", "add", name, "--active"]).ok();
    }
    // A fifth active one is fine: his hours, not a count, are the limit.
    s.slate(&["area", "add", "Pickleball", "--active"]).ok();
    let active = s.slate(&["areas", "--json"]).json();
    let active = active["interests"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["state"] == "active")
        .count();
    assert_eq!(active, 5);
    s.slate(&["area", "park", "pickle"]).ok();
    s.slate(&["area", "park", "bazel"]).ok();
    s.slate(&["area", "archive", "kern"]).ok();
    let run = s.slate(&["area", "start", "pickle"]);
    assert_eq!(run.stdout(), "Pickleball  active\n", "{}", run.stderr());

    let list = s.slate(&["areas", "--json"]).json();
    let names: Vec<&str> = list["interests"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["RL", "Rust", "Pickleball", "Bazel"],
        "archived hidden"
    );
    let all = s.slate(&["areas", "--all", "--json"]).json();
    assert_eq!(all["interests"].as_array().unwrap().len(), 5);

    let out = s
        .slate(&["area", "edit", "rust", "--why", "Safer systems code"])
        .ok();
    assert_eq!(out, "Updated Rust\n");
    let run = s.slate(&["area", "edit", "rust"]);
    assert_eq!(
        run.stderr(),
        "slate: nothing to change; pass --name or --why\n"
    );
    let run = s.slate(&["area", "show", "chess"]);
    assert_eq!(run.stderr(), "slate: no area \"chess\"\n");

    let out = s.slate(&["area", "week"]).ok();
    assert!(
        out.starts_with("RL     1h 00m  ████████████████████\n"),
        "{out}"
    );
    assert!(out.ends_with("Total  1h 00m\n"), "{out}");
}

#[test]
fn tasks_topics_and_habits_go_under_an_area() {
    let s = Server::with_spaces();
    s.slate(&["area", "add", "Photography", "--active"]).ok();

    let task = s
        .slate(&[
            "add",
            "Learn manual focus",
            "-s",
            "per",
            "-a",
            "photo",
            "--json",
        ])
        .json();
    let photo = s.slate(&["area", "show", "photography", "--json"]).json();
    assert_eq!(task["interest_id"], photo["id"]);
    assert_eq!(photo["next_task"]["identifier"], "PER-1");

    let edited = s.slate(&["edit", "PER-1", "-a", "none", "--json"]).json();
    assert_eq!(edited["interest_id"], serde_json::Value::Null);

    let topic = s
        .slate(&[
            "topic",
            "add",
            "Video",
            "-s",
            "per",
            "-a",
            "photography",
            "--json",
        ])
        .json();
    assert_eq!(topic["interest_id"], photo["id"]);
    s.slate(&["add", "Shoot b-roll", "-s", "per", "--topic", "video"])
        .ok();
    let habit = s
        .slate(&[
            "habit",
            "add",
            "Photo walk",
            "-s",
            "per",
            "-a",
            "photo",
            "--json",
        ])
        .json();
    assert_eq!(habit["interest_id"], photo["id"]);

    let photo = s.slate(&["area", "show", "photography", "--json"]).json();
    assert_eq!(photo["counts"]["open_tasks"], 1, "the topic's task");
    assert_eq!(photo["counts"]["habits"], 1);

    let run = s.slate(&["add", "x", "-s", "per", "-a", "chess"]);
    assert_eq!(run.stderr(), "slate: no area \"chess\"\n");
}

#[test]
fn work_can_be_in_several_areas() {
    let s = Server::with_spaces();
    for (id, name) in [("home", "Home"), ("garden", "Garden"), ("trips", "Trips")] {
        s.area(id, name);
    }
    let run = s.slate(&["topic", "add", "Shed", "-s", "per"]);
    assert!(run.stderr().contains("--area <AREA>"), "{}", run.stderr());
    let run = s.slate(&["topic", "add", "Shed", "-s", "per", "-a", "none"]);
    assert!(
        run.stderr().contains("at least one area"),
        "{}",
        run.stderr()
    );

    let shed = s
        .slate(&[
            "topic", "add", "Shed", "-s", "per", "-a", "gard", "-a", "home", "--json",
        ])
        .json();
    assert_eq!(
        shed["areas"],
        json!(["garden", "home"]),
        "the first is the main one"
    );
    let shed = s
        .slate(&["topic", "edit", "shed", "--remove-area", "garden", "--json"])
        .json();
    assert_eq!(shed["areas"], json!(["home"]));

    // A task in the topic is in its areas, and can be in more.
    let task = s
        .slate(&[
            "add",
            "Buy wood @shed",
            "-s",
            "per",
            "-a",
            "trips",
            "--json",
        ])
        .json();
    assert_eq!(task["areas"], json!(["home", "trips"]));
    let out = s.slate(&["show", "PER-1"]).ok();
    assert!(out.contains("in Home, Trips"), "{out}");
    let run = s.slate(&[
        "edit",
        "PER-1",
        "--add-area",
        "garden",
        "--remove-area",
        "home",
        "--remove-area",
        "trips",
        "--json",
    ]);
    assert_eq!(run.json()["areas"], json!(["home", "garden"]));
    assert_eq!(run.stderr(), "Still in home: its topic is in that area\n");

    s.slate(&["add", "Loose", "-s", "per"]).ok();
    let list = |args: &[&str]| s.slate(&[&["ls"], args].concat()).ok();
    for area in ["home", "garden"] {
        let out = list(&["--area", area]);
        assert!(out.contains("PER-1") && !out.contains("PER-2"), "{out}");
    }
    let out = list(&["--no-area"]);
    assert!(out.contains("PER-2") && !out.contains("PER-1"), "{out}");
}

#[test]
fn the_old_words_still_work() {
    let s = Server::with_spaces();
    s.slate(&["interest", "add", "Kernels"]).ok();
    s.slate(&[
        "project",
        "add",
        "Matmul",
        "-s",
        "per",
        "--interest",
        "kern",
    ])
    .ok();
    s.slate(&["add", "Tile it", "-s", "per", "--project", "mat"])
        .ok();
    s.slate(&["add", "Read up", "-s", "per", "-i", "kern"]).ok();
    s.slate(&["note", "add", "-p", "mat", "A paper"]).ok();
    assert!(s.slate(&["interests"]).ok().contains("Kernels"));
    assert!(s.slate(&["projects"]).ok().contains("Matmul"));
    assert!(s.slate(&["notes", "-p", "mat"]).ok().contains("A paper"));
    assert_eq!(s.slate(&["ls", "--inbox"]).ok(), "No tasks.\n");
    assert!(
        s.slate(&["ls", "--project", "mat"])
            .ok()
            .contains("Tile it")
    );
}
