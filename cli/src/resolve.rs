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
                "there are no spaces yet; open the web app once to make Work and Personal".into()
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
}
