//! Turning the names you type (`#errand`, `@launch`) into the ids the API
//! wants.

use serde_json::Value;

use crate::Ctx;
use crate::out::Fail;

/// The space everything new goes in. The API still wants one; the command
/// no longer shows them.
pub fn home(ctx: &Ctx) -> Result<String, Fail> {
    let list = ctx.api.get("/api/spaces")?;
    list["spaces"][0]["id"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| Fail::new("this slate isn't set up yet: open it in a browser first"))
}

/// Lowercase with spaces, `-` and `_` taken out: "Q1 planning" -> "q1planning".
pub fn squash(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && *c != '-' && *c != '_')
        .flat_map(char::to_lowercase)
        .collect()
}

/// Every label.
pub fn labels(ctx: &Ctx) -> Result<Vec<Value>, Fail> {
    Ok(ctx.api.get("/api/labels")?["labels"]
        .as_array()
        .cloned()
        .unwrap_or_default())
}

/// Every topic, archived ones too, so they can be named and brought back;
/// lists leave them out themselves.
pub fn topics(ctx: &Ctx) -> Result<Vec<Value>, Fail> {
    Ok(ctx.api.get("/api/projects?archived=include")?["projects"]
        .as_array()
        .cloned()
        .unwrap_or_default())
}

/// Ids of labels with this name (any case, spaces ignored).
pub fn label_ids(labels: &[Value], name: &str) -> Vec<String> {
    let name = squash(name.trim_start_matches('#'));
    labels
        .iter()
        .filter(|l| l["name"].as_str().is_some_and(|n| squash(n) == name))
        .filter_map(|l| l["id"].as_str().map(str::to_owned))
        .collect()
}

/// Picks a topic by name, as quick-add does: the whole name without
/// spaces, else the start of one. `None` if nothing matches.
pub fn find_topic<'a>(topics: &'a [Value], name: &str) -> Result<Option<&'a Value>, Fail> {
    let want = squash(name.trim_start_matches('@'));
    if want.is_empty() {
        return Ok(None);
    }
    let named = |p: &&Value| p["name"].as_str().map(squash).unwrap_or_default();
    let exact: Vec<&Value> = topics.iter().filter(|p| named(p) == want).collect();
    let found = if exact.is_empty() {
        topics
            .iter()
            .filter(|p| named(p).starts_with(&want))
            .collect()
    } else {
        exact
    };
    match found.as_slice() {
        [] => Ok(None),
        [one] => Ok(Some(one)),
        many => Err(Fail::new(format!(
            "{name:?} could be {}; say more",
            many.iter()
                .filter_map(|p| p["name"].as_str())
                .collect::<Vec<_>>()
                .join(" or ")
        ))),
    }
}

/// Like [`find_topic`], but it must exist.
pub fn pick_topic<'a>(topics: &'a [Value], name: &str) -> Result<&'a Value, Fail> {
    find_topic(topics, name)?.ok_or_else(|| Fail::new(format!("no topic {name:?}")))
}

/// Percent-encodes a query value.
pub fn enc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn topics_by_squashed_name_or_start() {
        let topics = vec![
            json!({"id": "h", "name": "Home"}),
            json!({"id": "q", "name": "Q1 planning"}),
            json!({"id": "q2", "name": "Q2 planning"}),
        ];
        let id = |n: &str| find_topic(&topics, n).unwrap().map(|p| p["id"].clone());
        assert_eq!(id("@home"), Some(json!("h")));
        assert_eq!(id("q1"), Some(json!("q")));
        assert_eq!(id("Q1-Planning"), Some(json!("q")));
        assert_eq!(id("nowhere"), None);
        assert!(find_topic(&topics, "q").is_err(), "two start with q");
    }

    #[test]
    fn labels_and_encoding() {
        let labels = vec![
            json!({"id": "e", "name": "errand"}),
            json!({"id": "e2", "name": "Errand"}),
        ];
        assert_eq!(label_ids(&labels, "#ERRAND"), ["e", "e2"]);
        assert_eq!(enc("a b&c/é"), "a%20b%26c%2F%C3%A9");
    }
}
