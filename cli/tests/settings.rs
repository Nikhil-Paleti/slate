mod common;

use common::Server;

#[test]
fn settings_start_empty_and_are_his_to_set() {
    let s = Server::with_spaces();
    assert_eq!(s.slate(&["settings"]).ok(), "evening starts  -\n");
    let v = s.slate(&["settings", "--json"]).json();
    assert!(v["evening_at"].is_null(), "no default");

    let v = s
        .slate(&["settings", "--evening", "21:30", "--json"])
        .json();
    assert_eq!(v["evening_at"], "21:30");
    assert_eq!(s.slate(&["settings"]).ok(), "evening starts  21:30\n");

    let run = s.slate(&["settings", "--evening", "9pm"]);
    assert_eq!(run.code(), 1, "not a 24-hour time");

    let v = s.slate(&["settings", "--evening", "none", "--json"]).json();
    assert!(v["evening_at"].is_null());
}
