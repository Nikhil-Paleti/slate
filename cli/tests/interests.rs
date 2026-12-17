mod common;

use common::Server;
use serde_json::json;

#[test]
fn interests_from_the_terminal() {
    let s = Server::with_spaces();
    let out = s.slate(&["interests"]).ok();
    assert_eq!(out, "No interests. Add one: slate interest add 'Rust'\n");

    let rl = s
        .slate(&[
            "interest",
            "add",
            "RL",
            "--why",
            "Better policies at work",
            "--json",
        ])
        .json();
    assert_eq!(rl["state"], "someday");
    assert_eq!(rl["why"], "Better policies at work");
    let run = s.slate(&["interest", "add", "rl"]);
    assert_eq!(run.stderr(), "slate: there's already an interest \"rl\"\n");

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

    let out = s.slate(&["interest", "start", "rl"]).ok();
    assert_eq!(out, "RL  active\n");
    let out = s.slate(&["interests"]).ok();
    assert_eq!(out, "RL  active  PER  1h 00m  PER-1 Train cartpole\n");

    let out = s.slate(&["interest", "show", "rl"]).ok();
    assert!(
        out.starts_with("RL  active  PER\nBetter policies at work\n"),
        "{out}"
    );
    assert!(out.contains("Next   PER-1 Train cartpole"), "{out}");
    assert!(out.contains("1h 00m this week, 1h 00m in all"), "{out}");

    for name in ["Rust", "Kernels", "Bazel"] {
        s.slate(&["interest", "add", name, "--active"]).ok();
    }
    // A fifth active one is fine: his hours, not a count, are the limit.
    s.slate(&["interest", "add", "Pickleball", "--active"]).ok();
    let active = s.slate(&["interests", "--json"]).json();
    let active = active["interests"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["state"] == "active")
        .count();
    assert_eq!(active, 5);
    s.slate(&["interest", "park", "pickle"]).ok();
    s.slate(&["interest", "park", "bazel"]).ok();
    s.slate(&["interest", "archive", "kern"]).ok();
    let run = s.slate(&["interest", "start", "pickle"]);
    assert_eq!(run.stdout(), "Pickleball  active\n", "{}", run.stderr());

    let list = s.slate(&["interests", "--json"]).json();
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
    let all = s.slate(&["interests", "--all", "--json"]).json();
    assert_eq!(all["interests"].as_array().unwrap().len(), 5);

    let out = s
        .slate(&["interest", "edit", "rust", "--why", "Safer systems code"])
        .ok();
    assert_eq!(out, "Updated Rust\n");
    let run = s.slate(&["interest", "edit", "rust"]);
    assert_eq!(
        run.stderr(),
        "slate: nothing to change; pass --name or --why\n"
    );
    let run = s.slate(&["interest", "show", "chess"]);
    assert_eq!(run.stderr(), "slate: no interest \"chess\"\n");

    let out = s.slate(&["interest", "week"]).ok();
    assert!(
        out.starts_with("RL     1h 00m  ████████████████████\n"),
        "{out}"
    );
    assert!(out.ends_with("Total  1h 00m\n"), "{out}");
}

#[test]
fn tasks_projects_and_habits_go_under_an_interest() {
    let s = Server::with_spaces();
    s.slate(&["interest", "add", "Photography", "--active"])
        .ok();

    let task = s
        .slate(&[
            "add",
            "Learn manual focus",
            "-s",
            "per",
            "-i",
            "photo",
            "--json",
        ])
        .json();
    let photo = s
        .slate(&["interest", "show", "photography", "--json"])
        .json();
    assert_eq!(task["interest_id"], photo["id"]);
    assert_eq!(photo["next_task"]["identifier"], "PER-1");

    let edited = s.slate(&["edit", "PER-1", "-i", "none", "--json"]).json();
    assert_eq!(edited["interest_id"], serde_json::Value::Null);

    let project = s
        .slate(&[
            "project",
            "add",
            "Video",
            "-s",
            "per",
            "-i",
            "photography",
            "--json",
        ])
        .json();
    assert_eq!(project["interest_id"], photo["id"]);
    s.slate(&["add", "Shoot b-roll", "-s", "per", "--project", "video"])
        .ok();
    let habit = s
        .slate(&[
            "habit",
            "add",
            "Photo walk",
            "-s",
            "per",
            "-i",
            "photo",
            "--json",
        ])
        .json();
    assert_eq!(habit["interest_id"], photo["id"]);

    let photo = s
        .slate(&["interest", "show", "photography", "--json"])
        .json();
    assert_eq!(photo["counts"]["open_tasks"], 1, "the project's task");
    assert_eq!(photo["counts"]["habits"], 1);

    // A task in a project takes the project's interest, not one of its own.
    let refused = "takes its project's interest";
    let run = s.slate(&[
        "add",
        "Color grade",
        "-s",
        "per",
        "--project",
        "video",
        "-i",
        "photo",
    ]);
    assert_eq!(run.code(), 1);
    assert!(run.stderr().contains(refused), "{}", run.stderr());
    let run = s.slate(&["edit", "PER-2", "-i", "photo"]);
    assert_eq!(run.code(), 1);
    assert!(run.stderr().contains(refused), "{}", run.stderr());

    let run = s.slate(&["add", "x", "-s", "per", "-i", "chess"]);
    assert_eq!(run.stderr(), "slate: no interest \"chess\"\n");
}
