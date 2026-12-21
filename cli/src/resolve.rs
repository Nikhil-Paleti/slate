//! Turning what you type (`per`, `Personal`, `WRK-12`) into the ids the API
//! wants.

use serde_json::Value;

use crate::Ctx;
use crate::out::Fail;

fn eq(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// Picks the space `name` means, by key, name or id, case-insensitive.
pub fn pick_space<'a>(spaces: &'a [Value], name: &str) -> Result<&'a Value, Fail> {
    let name = name.trim();
    spaces
        .iter()
        .find(|s| {
            ["key", "name", "id"]
                .iter()
                .any(|k| s[k].as_str().is_some_and(|v| eq(v, name)))
        })
        .ok_or_else(|| {
            let keys: Vec<&str> = spaces.iter().filter_map(|s| s["key"].as_str()).collect();
            Fail::new(if keys.is_empty() {
                "there are no spaces yet; make one with `slate space add`".into()
            } else {
                format!("no space {name:?}; use {}", keys.join(", "))
            })
        })
}

/// Every space, in order.
pub fn spaces(ctx: &Ctx) -> Result<Vec<Value>, Fail> {
    let list = ctx.api.get("/api/spaces")?;
    Ok(list["spaces"].as_array().cloned().unwrap_or_default())
}

/// The space for a command: `--space`, else the default (`slate use`).
/// `None` when neither is set, or for `all`.
pub fn space(ctx: &Ctx, flag: Option<&str>) -> Result<Option<Value>, Fail> {
    match flag.or(ctx.config.space.as_deref()) {
        None => Ok(None),
        Some(name) if eq(name.trim(), "all") => Ok(None),
        Some(name) => Ok(Some(pick_space(&spaces(ctx)?, name)?.clone())),
    }
}

/// Like [`space`], but one is needed.
pub fn need_space(ctx: &Ctx, flag: Option<&str>) -> Result<Value, Fail> {
    space(ctx, flag)?.ok_or_else(|| {
        Fail::new("which space? pass --space WRK (or set a default with `slate use WRK`)")
    })
}

/// Lowercase with spaces, `-` and `_` taken out: "Q1 planning" -> "q1planning".
pub fn squash(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && *c != '-' && *c != '_')
        .flat_map(char::to_lowercase)
        .collect()
}

/// Labels usable in `space` (its own and shared ones), or all of them.
pub fn labels(ctx: &Ctx, space: Option<&str>) -> Result<Vec<Value>, Fail> {
    let path = match space {
        Some(id) => format!("/api/labels?space={}", enc(id)),
        None => "/api/labels".into(),
    };
    Ok(ctx.api.get(&path)?["labels"]
        .as_array()
        .cloned()
        .unwrap_or_default())
}

/// Projects in `space`, or all of them.
/// Archived ones too, so they can be named and brought back; lists leave
/// them out themselves.
pub fn projects(ctx: &Ctx, space: Option<&str>) -> Result<Vec<Value>, Fail> {
    let path = match space {
        Some(id) => format!("/api/projects?archived=include&space={}", enc(id)),
        None => "/api/projects?archived=include".into(),
    };
    Ok(ctx.api.get(&path)?["projects"]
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

/// Picks a project by name, as quick-add does: the whole name without
/// spaces, else the start of one. `None` if nothing matches.
pub fn find_project<'a>(projects: &'a [Value], name: &str) -> Result<Option<&'a Value>, Fail> {
    let want = squash(name.trim_start_matches('@'));
    if want.is_empty() {
        return Ok(None);
    }
    let named = |p: &&Value| p["name"].as_str().map(squash).unwrap_or_default();
    let exact: Vec<&Value> = projects.iter().filter(|p| named(p) == want).collect();
    let found = if exact.is_empty() {
        projects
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
            "{name:?} could be {}; say more, or pass --space",
            many.iter()
                .filter_map(|p| p["name"].as_str())
                .collect::<Vec<_>>()
                .join(" or ")
        ))),
    }
}

/// Like [`find_project`], but it must exist.
pub fn pick_project<'a>(projects: &'a [Value], name: &str) -> Result<&'a Value, Fail> {
    find_project(projects, name)?.ok_or_else(|| Fail::new(format!("no project {name:?}")))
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
    fn spaces_by_key_name_or_id() {
        let spaces = vec![
            json!({"id": "w", "key": "WRK", "name": "Work"}),
            json!({"id": "p", "key": "PER", "name": "Personal"}),
        ];
        for name in ["per", "PER", "personal", " Personal ", "p"] {
            assert_eq!(pick_space(&spaces, name).unwrap()["id"], "p", "{name}");
        }
        let err = pick_space(&spaces, "home").unwrap_err();
        assert_eq!(err.message, "no space \"home\"; use WRK, PER");
    }

    #[test]
    fn projects_by_squashed_name_or_start() {
        let projects = vec![
            json!({"id": "h", "name": "Home"}),
            json!({"id": "q", "name": "Q1 planning"}),
            json!({"id": "q2", "name": "Q2 planning"}),
        ];
        let id = |n: &str| find_project(&projects, n).unwrap().map(|p| p["id"].clone());
        assert_eq!(id("@home"), Some(json!("h")));
        assert_eq!(id("q1"), Some(json!("q")));
        assert_eq!(id("Q1-Planning"), Some(json!("q")));
        assert_eq!(id("nowhere"), None);
        assert!(find_project(&projects, "q").is_err(), "two start with q");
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
