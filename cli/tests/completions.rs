mod common;

use common::Server;

#[test]
fn prints_completion_scripts() {
    let s = Server::start();
    for shell in ["bash", "zsh", "fish", "powershell"] {
        let out = s.slate_with(&["completions", shell], &[], None).ok();
        assert!(out.contains("slate"), "{shell}");
        assert!(out.contains("reopen"), "{shell} knows the commands");
    }
    let run = s.slate_with(&["completions", "tcsh"], &[], None);
    assert_eq!(run.code(), 2);
}
