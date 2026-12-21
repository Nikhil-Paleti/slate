//! The colour a new label gets when it's made from a quick-add line or the
//! CLI: one of mica's label hues (--mica-label-*), picked by its name, the
//! same as the web app's labelColor (web/src/lib/quickadd.ts).

/// mica's label hues, in the web app's order.
pub const PALETTE: [&str; 8] = [
    "#0090ff", "#f76b15", "#12a594", "#d6409f", "#8e4ec6", "#30a46c", "#ffc53d", "#e5484d",
];

/// A colour for a label named `name`, the same for any case of it.
pub fn color(name: &str) -> &'static str {
    // As the web app hashes: the first UTF-16 unit of each character.
    let mut h: u32 = 0;
    let mut buf = [0u16; 2];
    for c in name.to_lowercase().chars() {
        let unit = c.encode_utf16(&mut buf)[0];
        h = h.wrapping_mul(31).wrapping_add(u32::from(unit));
    }
    PALETTE[(h % PALETTE.len() as u32) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_match_the_web_app() {
        // Worked out with the web app's labelColor.
        for (name, want) in [
            ("health", "#8e4ec6"),
            ("Health", "#8e4ec6"),
            ("x", "#0090ff"),
            ("errand", "#12a594"),
            ("cuda", "#e5484d"),
            ("fence", "#f76b15"),
            ("Ünïcode", "#12a594"),
            ("🍕pizza", "#8e4ec6"),
        ] {
            assert_eq!(color(name), want, "{name}");
        }
    }
}
