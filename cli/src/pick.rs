//! Naming one thing in a numbered list, like a checklist item or a note,
//! by its number or its text.

use serde_json::Value;

use crate::out::Fail;

/// What a list's things are called in its errors.
pub struct Words {
    /// One of them: "item".
    pub one: &'static str,
    /// Before the numbered list: "the checklist is".
    pub all: &'static str,
    /// When there are none: "this task has no checklist yet".
    pub none: &'static str,
}

/// The thing `given` names: its number (1 is the first), its exact text
/// (any case), or the one thing whose text has it in it.
pub fn by_number_or_text<'a>(
    items: &'a [Value],
    given: &str,
    words: Words,
) -> Result<&'a Value, Fail> {
    let list = || {
        items
            .iter()
            .enumerate()
            .map(|(n, i)| format!("{} {}", n + 1, i["text"].as_str().unwrap_or_default()))
            .collect::<Vec<_>>()
            .join(", ")
    };
    if items.is_empty() {
        return Err(Fail::new(words.none));
    }
    let given = given.trim();
    if let Ok(n) = given.parse::<usize>() {
        return n
            .checked_sub(1)
            .and_then(|n| items.get(n))
            .ok_or_else(|| Fail::new(format!("no {} {n}; {} {}", words.one, words.all, list())));
    }
    let want = given.to_lowercase();
    let lower = |i: &Value| i["text"].as_str().unwrap_or_default().to_lowercase();
    if let Some(i) = items.iter().find(|i| lower(i) == want) {
        return Ok(i);
    }
    let found: Vec<&Value> = items.iter().filter(|i| lower(i).contains(&want)).collect();
    match found.as_slice() {
        [one] => Ok(one),
        [] => Err(Fail::new(format!(
            "no {} {given:?}; {} {}",
            words.one,
            words.all,
            list()
        ))),
        _ => Err(Fail::new(format!(
            "{given:?} could be more than one {}; use its number: {}",
            words.one,
            list()
        ))),
    }
}
