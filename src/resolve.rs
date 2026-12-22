//! One way to turn a name someone typed into a row, for spaces, projects,
//! labels and interests alike, as the web app's quick add and the CLI read
//! them: the id itself first, then a name that matches once squashed (case,
//! spaces, `-` and `_` don't count), then the one name that starts with it.
//! Two rows that fit equally are never picked between: the caller says
//! which with more of the name or the id.

/// Lowercase with spaces, `-` and `_` taken out: "Q1 planning" -> "q1planning".
pub fn squash(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && *c != '-' && *c != '_')
        .flat_map(char::to_lowercase)
        .collect()
}

/// What a name picked out.
#[derive(Debug)]
pub enum Pick<'a, T> {
    One(&'a T),
    /// Nothing fits.
    None,
    /// More than one fits equally well.
    Many(Vec<&'a T>),
}

/// Picks the row `given` means. `id` gives a row's id; `names` its names
/// (a space has a key and a name).
pub fn pick<'a, T>(
    given: &str,
    rows: &'a [T],
    id: impl Fn(&T) -> &str,
    names: impl Fn(&T) -> Vec<&str>,
) -> Pick<'a, T> {
    find(given, rows, id, names, true)
}

/// Like [`pick`] without the start of a name: for "is this name taken?".
pub fn exact<'a, T>(
    given: &str,
    rows: &'a [T],
    id: impl Fn(&T) -> &str,
    names: impl Fn(&T) -> Vec<&str>,
) -> Pick<'a, T> {
    find(given, rows, id, names, false)
}

fn find<'a, T>(
    given: &str,
    rows: &'a [T],
    id: impl Fn(&T) -> &str,
    names: impl Fn(&T) -> Vec<&str>,
    starts: bool,
) -> Pick<'a, T> {
    let given = given.trim();
    if let Some(row) = rows.iter().find(|r| id(r) == given) {
        return Pick::One(row);
    }
    let want = squash(given);
    if want.is_empty() {
        return Pick::None;
    }
    let exact: Vec<&T> = rows
        .iter()
        .filter(|r| names(r).iter().any(|n| squash(n) == want))
        .collect();
    let starts: Vec<&T> = rows
        .iter()
        .filter(|r| starts && names(r).iter().any(|n| squash(n).starts_with(&want)))
        .collect();
    match (exact.as_slice(), starts.as_slice()) {
        ([one], _) | ([], [one]) => Pick::One(one),
        ([], []) => Pick::None,
        ([], _) => Pick::Many(starts),
        _ => Pick::Many(exact),
    }
}

/// `"a", "b" or "c"`, for an error that names the rows that fit.
pub fn either(names: impl IntoIterator<Item = impl AsRef<str>>) -> String {
    let names: Vec<String> = names
        .into_iter()
        .map(|n| format!("{:?}", n.as_ref()))
        .collect();
    match names.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<(&'static str, &'static str)> {
        vec![
            ("p1", "Q1 planning"),
            ("p2", "Launch"),
            ("p3", "Launch party"),
            ("p4", "Rust"),
            ("p5", "rust"),
        ]
    }

    fn picked(given: &str) -> Result<&'static str, Vec<&'static str>> {
        let rows = rows();
        match pick(given, &rows, |r| r.0, |r| vec![r.1]) {
            Pick::One(r) => Ok(r.0),
            Pick::None => Err(vec![]),
            Pick::Many(m) => Err(m.iter().map(|r| r.0).collect()),
        }
    }

    #[test]
    fn id_then_squashed_name_then_a_unique_start() {
        assert_eq!(picked("p3"), Ok("p3"));
        assert_eq!(picked(" q1-Planning "), Ok("p1"));
        assert_eq!(picked("q1"), Ok("p1"));
        assert_eq!(picked("launch"), Ok("p2"), "a whole name beats a start");
        assert_eq!(picked("launchp"), Ok("p3"));
        assert_eq!(picked("lau"), Err(vec!["p2", "p3"]));
        assert_eq!(picked("RUST"), Err(vec!["p4", "p5"]), "two of one name");
        assert_eq!(picked("nope"), Err(vec![]));
        assert_eq!(picked("  "), Err(vec![]));
        let rows = rows();
        let exact_id = |g| match exact(g, &rows, |r| r.0, |r| vec![r.1]) {
            Pick::One(r) => Some(r.0),
            _ => None,
        };
        assert_eq!(exact_id("q1 planning"), Some("p1"));
        assert_eq!(exact_id("q1"), None, "a start isn't the name");
    }

    #[test]
    fn either_lists_names() {
        assert_eq!(either(["a"]), "\"a\"");
        assert_eq!(either(["a", "b", "c"]), "\"a\", \"b\" or \"c\"");
    }
}
