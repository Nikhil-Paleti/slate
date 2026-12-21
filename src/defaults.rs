//! What a new row starts with when whoever makes it leaves a field out, in
//! one place, so the web app, the CLI, the API and agents make the same row.

/// A new project is under way: the web app and the CLI make them Active.
pub const PROJECT_STATUS: &str = "active";

/// The web app's label colours (web/src/lib/quickadd.ts).
const LABEL_COLORS: [&str; 8] = [
    "#0090ff", "#f76b15", "#12a594", "#d6409f", "#8e4ec6", "#30a46c", "#ffc53d", "#e5484d",
];

/// A colour for a new label, steady for the same name, as the web app's
/// quick add picks it (`labelColor`).
pub fn label_color(name: &str) -> &'static str {
    let h = name.to_lowercase().encode_utf16().fold(0u32, |h, unit| {
        h.wrapping_mul(31).wrapping_add(u32::from(unit))
    });
    LABEL_COLORS[h as usize % LABEL_COLORS.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_colors_match_the_web_app() {
        // labelColor('bug') and labelColor('Errand') in web/src/lib/quickadd.ts.
        for (name, color) in [
            ("bug", "#8e4ec6"),
            ("Errand", "#12a594"),
            ("waiting", "#30a46c"),
            ("a-very-long-label-name-that-overflows", "#ffc53d"),
        ] {
            assert_eq!(label_color(name), color, "{name}");
        }
    }
}
