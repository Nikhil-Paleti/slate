mod common;

use common::Server;
use serde_json::json;

#[test]
fn spaces_from_the_terminal() {
    let s = Server::new();
    let out = s.slate(&["spaces"]).ok();
    assert_eq!(out, "No spaces. Add one: slate space add 'Rust'\n");

    let rl = s
        .slate(&[
            "space",
            "add",
            "RL",
            "--why",
            "Better policies at work",
            "--json",
        ])
        .json();
    assert_eq!(rl["state"], "someday");
    assert_eq!(rl["why"], "Better policies at work");
    let run = s.slate(&["space", "add", "rl"]);
    assert_eq!(run.stderr(), "slate: there's already a space \"rl\"\n");

    // A task under RL, with time on it.
    let id = rl["id"].as_str().unwrap();
    s.task(json!({"id": "t", "title": "Train cartpole", "space_id": id, "status": "todo", "estimate": 60}));
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    s.api(
        "POST",
        "/api/v2/tasks/t/time",
        Some(json!({"started_at": now - 90 * 60_000, "ended_at": now - 30 * 60_000})),
    );

    let out = s.slate(&["space", "start", "rl"]).ok();
    assert_eq!(out, "RL  active\n");
    let out = s.slate(&["spaces"]).ok();
    assert_eq!(out, "RL  active  1h 00m  task-001 Train cartpole\n");

    let out = s.slate(&["space", "show", "rl"]).ok();
    assert!(
        out.starts_with("RL  active\nBetter policies at work\n"),
        "{out}"
    );
    assert!(out.contains("Next   task-001 Train cartpole"), "{out}");
    assert!(out.contains("1h 00m this week, 1h 00m in all"), "{out}");

    for name in ["Rust", "Kernels", "Bazel"] {
        s.slate(&["space", "add", name, "--active"]).ok();
    }
    // A fifth active one is fine: his hours, not a count, are the limit.
    s.slate(&["space", "add", "Pickleball", "--active"]).ok();
    let active = s.slate(&["spaces", "--json"]).json();
    let active = active["spaces"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["state"] == "active")
        .count();
    assert_eq!(active, 5);
    s.slate(&["space", "park", "pickle"]).ok();
    s.slate(&["space", "park", "bazel"]).ok();
    s.slate(&["space", "close", "kern"]).ok();
    let run = s.slate(&["space", "start", "pickle"]);
    assert_eq!(run.stdout(), "Pickleball  active\n", "{}", run.stderr());

    let list = s.slate(&["spaces", "--json"]).json();
    let names: Vec<&str> = list["spaces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["RL", "Rust", "Pickleball", "Bazel"],
        "closed hidden"
    );
    let all = s.slate(&["spaces", "--all", "--json"]).json();
    assert_eq!(all["spaces"].as_array().unwrap().len(), 5);

    let out = s
        .slate(&["space", "edit", "rust", "--why", "Safer systems code"])
        .ok();
    assert_eq!(out, "Updated Rust\n");
    let run = s.slate(&["space", "edit", "rust"]);
    assert_eq!(
        run.stderr(),
        "slate: nothing to change; pass --name, --why, -d, --color or --icon\n"
    );
    let run = s.slate(&["space", "show", "chess"]);
    assert_eq!(
        run.stderr(),
        "slate: no space \"chess\"; slate spaces lists them\n"
    );

    let out = s.slate(&["space", "week"]).ok();
    assert!(
        out.starts_with("RL     1h 00m  ████████████████████\n"),
        "{out}"
    );
    assert!(out.ends_with("Total  1h 00m\n"), "{out}");
}

#[test]
fn tasks_topics_and_habits_go_under_a_space() {
    let s = Server::new();
    s.slate(&["space", "add", "Photography", "--active"]).ok();

    let task = s
        .slate(&[
            "add",
            "Learn manual focus 1h today",
            "-s",
            "photo",
            "--json",
        ])
        .json();
    let photo = s.slate(&["space", "show", "photography", "--json"]).json();
    assert_eq!(task["space_id"], photo["id"]);
    assert_eq!(photo["next_task"]["short_id"], "task-001");

    let edited = s
        .slate(&["edit", "task-001", "-s", "none", "--json"])
        .json();
    assert_eq!(edited["space_id"], serde_json::Value::Null);

    let topic = s
        .slate(&["topic", "add", "Video", "-s", "photography", "--json"])
        .json();
    assert_eq!(topic["space_id"], photo["id"]);
    s.slate(&["add", "Shoot b-roll 1h today", "--topic", "video"])
        .ok();
    let habit = s
        .slate(&["habit", "add", "Photo walk", "-s", "photo", "--json"])
        .json();
    assert_eq!(habit["space_id"], photo["id"]);

    let photo = s.slate(&["space", "show", "photography", "--json"]).json();
    assert_eq!(photo["counts"]["open_tasks"], 1, "the topic's task");
    assert_eq!(photo["counts"]["habits"], 1);

    let run = s.slate(&["add", "x", "-s", "chess"]);
    assert_eq!(
        run.stderr(),
        "slate: no space \"chess\"; slate spaces lists them\n"
    );
}

#[test]
fn work_can_be_in_several_spaces() {
    let s = Server::new();
    for (id, name) in [("home", "Home"), ("garden", "Garden"), ("trips", "Trips")] {
        s.space(id, name);
    }
    let run = s.slate(&["topic", "add", "Shed"]);
    assert!(run.stderr().contains("--space <SPACE>"), "{}", run.stderr());
    let run = s.slate(&["topic", "add", "Shed", "-s", "none"]);
    assert!(
        run.stderr().contains("at least one space"),
        "{}",
        run.stderr()
    );

    let shed = s
        .slate(&["topic", "add", "Shed", "-s", "gard", "-s", "home", "--json"])
        .json();
    assert_eq!(
        shed["spaces"],
        json!(["garden", "home"]),
        "the first is the main one"
    );
    let shed = s
        .slate(&[
            "topic",
            "edit",
            "shed",
            "--remove-space",
            "garden",
            "--json",
        ])
        .json();
    assert_eq!(shed["spaces"], json!(["home"]));

    // A task in the topic is in its spaces, and can be in more.
    let task = s
        .slate(&["add", "Buy wood 1h today @shed", "-s", "trips", "--json"])
        .json();
    assert_eq!(task["spaces"], json!(["home", "trips"]));
    let out = s.slate(&["show", "task-001"]).ok();
    assert!(out.contains("in Home, Trips"), "{out}");
    let run = s.slate(&[
        "edit",
        "task-001",
        "--add-space",
        "garden",
        "--remove-space",
        "home",
        "--remove-space",
        "trips",
        "--json",
    ]);
    assert_eq!(run.json()["spaces"], json!(["home", "garden"]));
    assert_eq!(run.stderr(), "Still in home: its topic is in that space\n");

    s.slate(&["add", "Loose 1h today"]).ok();
    let list = |args: &[&str]| s.slate(&[&["ls"], args].concat()).ok();
    for space in ["home", "garden"] {
        let out = list(&["--space", space]);
        assert!(
            out.contains("task-001") && !out.contains("task-002"),
            "{out}"
        );
    }
    let out = list(&["--no-space"]);
    assert!(
        out.contains("task-002") && !out.contains("task-001"),
        "{out}"
    );
}

#[test]
fn a_space_has_a_description_a_color_and_an_icon() {
    let s = Server::new();
    let home = s
        .slate(&[
            "space",
            "add",
            "Home",
            "--key",
            "HOM",
            "-d",
            "The **house**.",
            "--color",
            "Teal",
            "--icon",
            "house",
            "--json",
        ])
        .json();
    assert_eq!(home["notes"], "The **house**.");
    assert_eq!(home["color"], "teal");
    assert_eq!(home["icon"], "house");
    let home = s
        .slate(&[
            "space", "edit", "home", "--name", "House", "--color", "none", "--icon", "none",
            "--json",
        ])
        .json();
    assert_eq!(home["name"], "House");
    assert_eq!((&home["color"], &home["icon"]), (&json!(""), &json!("")));
    assert_eq!(home["notes"], "The **house**.", "untouched");

    let run = s.slate(&["space", "edit", "house", "--color", "beige"]);
    assert_eq!(run.code(), 2);
    let run = s.slate(&["space", "edit", "house", "--icon", "a b"]);
    assert!(
        run.stderr().contains("isn't an icon name"),
        "{}",
        run.stderr()
    );
}

#[test]
fn the_old_words_still_work() {
    let s = Server::new();
    s.slate(&["interest", "add", "Kernels"]).ok();
    s.slate(&["project", "add", "Matmul", "--interest", "kern"])
        .ok();
    s.slate(&["add", "Tile it 1h today", "--project", "mat"])
        .ok();
    s.slate(&["add", "Read up 1h today", "-i", "kern"]).ok();
    s.slate(&["area", "add", "Rust"]).ok();
    s.slate(&["add", "Borrow checker 1h today", "-a", "rust"])
        .ok();
    s.slate(&["edit", "task-003", "--add-area", "kern"]).ok();
    assert!(s.slate(&["ls", "--area", "kern"]).ok().contains("Borrow"));
    assert!(s.slate(&["areas"]).ok().contains("Rust"));
    s.slate(&["note", "add", "-p", "mat", "A paper"]).ok();
    assert!(s.slate(&["interests"]).ok().contains("Kernels"));
    assert!(s.slate(&["projects"]).ok().contains("Matmul"));
    assert!(s.slate(&["notes", "-p", "mat"]).ok().contains("A paper"));
    for none in ["--inbox", "--no-area"] {
        assert_eq!(s.slate(&["ls", none]).ok(), "No tasks or notes.\n");
    }
    assert!(
        s.slate(&["ls", "--project", "mat"])
            .ok()
            .contains("Tile it")
    );
}

#[test]
fn deleting_one_says_where_its_work_goes() {
    let s = Server::new();
    for (id, name) in [("home", "Home"), ("garden", "Garden"), ("trips", "Trips")] {
        s.space(id, name);
    }
    s.slate(&["topic", "add", "Shed", "-s", "home"]).ok();
    s.slate(&["add", "Buy hinges 15m fri", "-s", "home"]).ok();
    s.slate(&["add", "Book a cabin 15m fri", "-s", "trips"])
        .ok();
    let rm = |args: &[&str]| s.slate(&[&["space", "rm"], args].concat());

    for (args, says) in [
        (&["Home", "-y"][..], "--move-to"),
        (&["Hom", "--with-everything", "-y"], "in full"),
        (&["Home", "--move-to", "home", "-y"], "another space"),
        (&["Home", "--with-everything"], "pass --yes"),
    ] {
        let run = rm(args);
        assert_ne!(run.code(), 0, "{args:?}");
        assert!(run.stderr().contains(says), "{args:?}: {}", run.stderr());
    }

    assert_eq!(
        rm(&["home", "--move-to", "gar", "-y"]).ok(),
        "Deleted Home: its work goes to Garden. slate space restore \"Home\" undoes it.\n"
    );
    let out = s.slate(&["ls", "-s", "garden"]).ok();
    assert!(out.contains("Buy hinges"), "{out}");
    let shed = s.slate(&["topics", "--json"]).json();
    assert_eq!(shed["topics"][0]["spaces"], json!(["garden"]));

    let gone = rm(&["Trips", "--with-everything", "-y", "--json"]).json();
    assert_eq!(gone["deleted_with_it"]["tasks"], 1);
    let left = s.slate(&["spaces"]).ok();
    assert!(left.contains("Garden") && !left.contains("Trips"), "{left}");
    assert!(!s.slate(&["ls", "-a"]).ok().contains("cabin"));
}

#[test]
fn a_deleted_space_comes_back_with_its_work() {
    let s = Server::new();
    for (id, name) in [("home", "Home"), ("garden", "Garden")] {
        s.space(id, name);
    }
    s.slate(&["topic", "add", "Shed", "-s", "home"]).ok();
    s.slate(&["add", "Buy hinges 15m fri", "-s", "home"]).ok();
    s.slate(&["add", "Book a cabin 15m fri", "-s", "home"]).ok();

    let restore = ["space", "restore", "home"];
    s.slate(&["space", "rm", "Home", "--with-everything", "-y"])
        .ok();
    assert_eq!(s.slate(&restore).ok(), "Restored Home with its work\n");
    let out = s.slate(&["ls", "-s", "home"]).ok();
    assert!(
        out.contains("Buy hinges") && out.contains("Book a cabin"),
        "{out}"
    );
    let run = s.slate(&restore);
    assert_ne!(run.code(), 0);
    assert!(
        run.stderr().contains("no deleted space"),
        "{}",
        run.stderr()
    );

    s.slate(&["space", "rm", "Home", "--move-to", "Garden", "-y"])
        .ok();
    s.space("trips", "Trips");
    s.slate(&["topic", "edit", "Shed", "--space", "Trips"]).ok();
    assert_eq!(
        s.slate(&restore).ok(),
        "Restored Home. Moved since, so left where it is: Shed\n"
    );
}
