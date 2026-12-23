mod common;

use common::{READ_TOKEN, Server, TOKEN};

#[test]
fn login_checks_the_token_and_saves_it() {
    let s = Server::start();
    let run = s.slate_with(&["login", "--with-token"], &[], Some(&format!("{TOKEN}\n")));
    let out = run.ok();
    assert!(
        out.contains("as Nikhil, token \"test-cli\" (read-write)"),
        "{out}"
    );

    let saved: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(s.config_file()).unwrap()).unwrap();
    assert_eq!(saved["token"], TOKEN);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(s.config_file())
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "only you can read the token");
    }

    // Now signed in without SLATE_TOKEN.
    let me = s.slate_with(&["whoami", "--json"], &[], None).json();
    assert_eq!(me["user"], "Nikhil");
    assert_eq!(me["token"], "test-cli");

    let out = s.slate_with(&["logout"], &[], None).ok();
    assert!(out.contains("Forgot the saved token"), "{out}");
    let run = s.slate_with(&["whoami"], &[], None);
    assert_eq!(run.code(), 3);
    assert!(run.stderr().contains("not signed in"), "{}", run.stderr());
}

#[test]
fn a_bad_token_is_not_saved() {
    let s = Server::start();
    let run = s.slate_with(&["login", "--with-token"], &[], Some("tsr_nope"));
    assert_eq!(run.code(), 3, "{}", run.stderr());
    assert!(!common::exists(&s.config_file()));
}

#[test]
fn a_read_only_token_is_flagged() {
    let s = Server::start();
    let run = s.slate_with(&["login", "--with-token"], &[], Some(READ_TOKEN));
    run.ok();
    assert!(run.stderr().contains("read-only"), "{}", run.stderr());
}

#[test]
fn json_errors_go_to_stderr() {
    let s = Server::start();
    let run = s.slate_with(&["whoami", "--json"], &[("SLATE_TOKEN", "tsr_nope")], None);
    assert_eq!(run.code(), 3);
    assert_eq!(run.stdout(), "");
    let err: serde_json::Value = serde_json::from_str(&run.stderr()).unwrap();
    assert_eq!(err["error"]["code"], "unauthorized");
}

#[test]
fn env_token_works_without_a_file() {
    let s = Server::start();
    let out = s.slate(&["whoami"]).ok();
    assert!(out.starts_with("Nikhil, token \"test-cli\""), "{out}");
}

#[test]
fn plain_http_is_refused_except_to_this_computer() {
    let s = Server::start();
    let url = "http://slate.example.com";
    let run = s.slate_with(&["login", "--with-token", "--url", url], &[], Some(TOKEN));
    assert_ne!(run.code(), 0, "{}", run.stdout());
    assert!(
        run.stderr().contains("sent in the clear"),
        "{}",
        run.stderr()
    );
    assert!(!common::exists(&s.config_file()));

    let run = s.slate_with(
        &["whoami"],
        &[("SLATE_TOKEN", TOKEN), ("SLATE_URL", url)],
        None,
    );
    assert_ne!(run.code(), 0, "{}", run.stdout());
    assert!(
        run.stderr().contains("must start with https://"),
        "{}",
        run.stderr()
    );

    // The test server itself is plain http on 127.0.0.1, which is fine.
    s.slate(&["whoami"]).ok();
}

#[test]
fn a_web_page_is_not_slate() {
    let s = Server::web_page();
    let run = s.slate_with(&["login", "--with-token"], &[], Some(TOKEN));
    assert_ne!(run.code(), 0, "{}", run.stdout());
    assert!(
        run.stderr().contains("was a web page, not slate's data"),
        "{}",
        run.stderr()
    );
    assert!(!common::exists(&s.config_file()));
    assert_ne!(s.slate(&["ls"]).code(), 0);
}

#[test]
fn there_is_no_built_in_server() {
    let s = Server::start();
    let run = s.slate_with(
        &["whoami"],
        &[("SLATE_TOKEN", TOKEN), ("SLATE_URL", "")],
        None,
    );
    assert_ne!(run.code(), 0, "{}", run.stdout());
    assert!(
        run.stderr().contains("no slate server set"),
        "{}",
        run.stderr()
    );

    let run = s.slate_with(
        &["login", "--with-token"],
        &[("SLATE_URL", "")],
        Some(TOKEN),
    );
    assert_ne!(run.code(), 0, "{}", run.stdout());
    assert!(
        run.stderr().contains("which slate server"),
        "{}",
        run.stderr()
    );
    assert!(!common::exists(&s.config_file()));
}

#[test]
fn login_remembers_the_server() {
    let s = Server::start();
    s.slate_with(
        &["login", "--with-token", "--url", &s.url],
        &[("SLATE_URL", "")],
        Some(TOKEN),
    )
    .ok();
    let saved: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(s.config_file()).unwrap()).unwrap();
    assert_eq!(saved["url"], s.url.as_str());
    let me = s
        .slate_with(&["whoami", "--json"], &[("SLATE_URL", "")], None)
        .json();
    assert_eq!(me["user"], "Nikhil");
}

#[test]
fn keep_token_only_changes_the_server() {
    let s = Server::start();
    let run = s.slate_with(
        &["login", "--keep-token", "--url", &s.url],
        &[("SLATE_URL", "")],
        None,
    );
    assert_ne!(run.code(), 0);
    assert!(run.stderr().contains("no saved token"), "{}", run.stderr());

    // A token saved before there was a server to save with it.
    std::fs::create_dir_all(s.config.path()).unwrap();
    std::fs::write(s.config_file(), format!("{{\"token\": \"{TOKEN}\"}}")).unwrap();
    s.slate_with(
        &["login", "--keep-token", "--url", &s.url],
        &[("SLATE_URL", "")],
        None,
    )
    .ok();
    let saved: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(s.config_file()).unwrap()).unwrap();
    assert_eq!(saved["url"], s.url.as_str());
    assert_eq!(saved["token"], TOKEN);
}

#[test]
fn a_server_from_before_says_so() {
    let s = Server::new();
    let url = format!("{}/old", s.url);
    let run = s.slate_with(&["login", "--with-token", "--url", &url], &[], Some(TOKEN));
    assert_eq!(run.code(), 1);
    assert_eq!(
        run.stderr(),
        "slate: this slate server is older than this command: update the server first\n"
    );
    assert!(!common::exists(&s.config_file()));
}
