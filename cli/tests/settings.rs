mod common;

use common::Server;

#[test]
fn settings_start_empty_and_are_his_to_set() {
    let s = Server::with_spaces();
    assert_eq!(
        s.slate(&["settings"]).ok(),
        "evening starts  -\nweek starts     -\narchive         -\ntasks open in   -\ntopics open in  -\nareas open in   -\nsubtasks        folded\ntheme           -\n"
    );
    let v = s.slate(&["settings", "--json"]).json();
    assert!(v["evening_at"].is_null(), "no default");

    let v = s
        .slate(&["settings", "--evening", "21:30", "--json"])
        .json();
    assert_eq!(v["evening_at"], "21:30");
    assert_eq!(
        s.slate(&["settings"]).ok(),
        "evening starts  21:30\nweek starts     -\narchive         -\ntasks open in   -\ntopics open in  -\nareas open in   -\nsubtasks        folded\ntheme           -\n"
    );

    let run = s.slate(&["settings", "--evening", "9pm"]);
    assert_eq!(run.code(), 1, "not a 24-hour time");

    let v = s.slate(&["settings", "--evening", "none", "--json"]).json();
    assert!(v["evening_at"].is_null());

    let v = s
        .slate(&["settings", "--week-start", "sun", "--json"])
        .json();
    assert_eq!(v["week_start"], 0);
    assert!(
        s.slate(&["settings"])
            .ok()
            .contains("week starts     Sunday")
    );
    let run = s.slate(&["settings", "--week-start", "funday"]);
    assert_eq!(run.code(), 1, "not a weekday");
    let v = s
        .slate(&["settings", "--week-start", "none", "--json"])
        .json();
    assert!(v["week_start"].is_null());

    let v = s
        .slate(&["settings", "--archive-after", "6m", "--json"])
        .json();
    assert_eq!(v["archive_after_days"], 180);
    assert!(
        s.slate(&["settings"])
            .ok()
            .contains("archive         180 days after closing")
    );
    assert_eq!(s.slate(&["settings", "--archive-after", "soon"]).code(), 1);
    let v = s
        .slate(&["settings", "--archive-after", "none", "--json"])
        .json();
    assert!(v["archive_after_days"].is_null());

    let v = s.slate(&["settings", "--open-in", "side", "--json"]).json();
    assert_eq!(v["open_in"], "side");
    assert!(
        s.slate(&["settings"])
            .ok()
            .contains("tasks open in   side bar")
    );
    assert_ne!(s.slate(&["settings", "--open-in", "popup"]).code(), 0);
    let v = s.slate(&["settings", "--open-in", "none", "--json"]).json();
    assert!(v["open_in"].is_null());

    let v = s
        .slate(&["settings", "--topic-view", "list", "--area-view", "tasks"])
        .ok();
    assert!(
        v.contains("topics open in  list\nareas open in   tasks\n"),
        "{v}"
    );
    assert_ne!(s.slate(&["settings", "--area-view", "board"]).code(), 0);
    let v = s
        .slate(&["settings", "--topic-view", "none", "--json"])
        .json();
    assert!(v["topic_view"].is_null());
    assert_eq!(v["area_view"], "tasks");

    let v = s.slate(&["settings", "--expand-subtasks", "on"]).ok();
    assert!(v.contains("subtasks        expanded\n"), "{v}");
    let v = s
        .slate(&["settings", "--expand-subtasks", "off", "--json"])
        .json();
    assert_eq!(v["expand_subtasks"], false);
    assert_ne!(
        s.slate(&["settings", "--expand-subtasks", "none"]).code(),
        0
    );

    let v = s.slate(&["settings", "--theme", "Green"]).ok();
    assert!(v.ends_with("theme           green\n"), "{v}");
    assert_ne!(s.slate(&["settings", "--theme", "beige"]).code(), 0);
}
