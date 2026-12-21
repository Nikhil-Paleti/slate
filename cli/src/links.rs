//! Links between tasks: `slate link PER-9 blocks PER-17`, `slate unlink
//! PER-9 PER-17`, and the Links part of `slate show`.

use serde_json::{Value, json};

use crate::Ctx;
use crate::out::{Done, Fail, Style, table};
use crate::resolve::enc;
use crate::tasks::get;

/// The kinds a link can be, with the words people type for them.
fn kind(word: &str) -> Result<&'static str, Fail> {
    match word.to_lowercase().replace(['_', ' '], "-").as_str() {
        "blocks" | "block" => Ok("blocks"),
        "relates" | "relates-to" | "related" | "relate" => Ok("relates"),
        "source" | "source-of" | "led-to" => Ok("source"),
        _ => Err(Fail::new(format!(
            "no link kind {word:?}: use blocks, relates or source"
        ))),
    }
}

/// How a link reads from one task's side, from the server's `role`.
fn words(role: &str) -> &'static str {
    match role {
        "blocks" => "blocks",
        "blocked_by" => "blocked by",
        "source_of" => "led to",
        "came_from" => "came from",
        _ => "relates to",
    }
}

fn key(task: &Value) -> &str {
    task["identifier"].as_str().unwrap_or("?")
}

fn id(task: &Value) -> &str {
    task["id"].as_str().unwrap_or_default()
}

/// `slate link PER-9 blocks PER-17`.
pub fn link(ctx: &Ctx, from: &str, how: &str, to: &str) -> Done {
    let kind = kind(how)?;
    let (a, b) = (get(ctx, from)?, get(ctx, to)?);
    let link = ctx.api.post(
        "/api/links",
        &json!({ "from": id(&a), "to": id(&b), "kind": kind }),
    )?;
    let role = if kind == "source" { "source_of" } else { kind };
    ctx.out.show(&link, || {
        format!(
            "{} {} {} {}",
            key(&a),
            words(role),
            key(&b),
            b["title"].as_str().unwrap_or("")
        )
    });
    Ok(())
}

/// `slate unlink PER-9 PER-17`: removes the links between two tasks, or
/// only those of one kind.
pub fn unlink(ctx: &Ctx, one: &str, other: &str, how: Option<&str>) -> Done {
    let only = how.map(kind).transpose()?;
    let (a, b) = (get(ctx, one)?, get(ctx, other)?);
    let ids: Vec<String> = a["links"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|l| l["task"]["id"] == b["id"] && only.is_none_or(|k| l["kind"] == k))
        .filter_map(|l| l["id"].as_str().map(str::to_owned))
        .collect();
    if ids.is_empty() {
        return Err(Fail::new(format!(
            "no link between {} and {}",
            key(&a),
            key(&b)
        )));
    }
    for link in &ids {
        ctx.api.delete(&format!("/api/links/{}", enc(link)))?;
    }
    let n = ids.len();
    ctx.out.show(&json!({ "removed": ids }), || {
        let s = if n == 1 { "" } else { "s" };
        format!("Removed {n} link{s} between {} and {}", key(&a), key(&b))
    });
    Ok(())
}

/// The Links part of `slate show`.
pub fn text(st: Style, links: &[Value]) -> String {
    let rows: Vec<Vec<String>> = links
        .iter()
        .map(|l| {
            vec![
                format!("  {}", st.dim(words(l["role"].as_str().unwrap_or("")))),
                key(&l["task"]).to_owned(),
                l["task"]["title"].as_str().unwrap_or("").to_owned(),
            ]
        })
        .collect();
    format!("{}\n{}", st.bold("Links"), table(&rows))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_people_type() {
        assert_eq!(kind("Blocks").ok(), Some("blocks"));
        assert_eq!(kind("relates to").ok(), Some("relates"));
        assert_eq!(kind("led_to").ok(), Some("source"));
        assert!(kind("parent").is_err());
    }

    #[test]
    fn the_links_part() {
        let st = Style { on: false };
        let links = [
            json!({"role": "blocked_by", "task": {"identifier": "PER-9", "title": "Sand the doors"}}),
            json!({"role": "came_from", "task": {"identifier": "PER-25", "title": "Paint swatches"}}),
        ];
        let out = text(st, &links);
        assert!(out.starts_with("Links\n"), "{out}");
        assert!(out.contains("blocked by  PER-9   Sand the doors"), "{out}");
        assert!(out.contains("came from   PER-25  Paint swatches"), "{out}");
    }
}
