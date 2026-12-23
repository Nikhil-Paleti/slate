//! The colors a space, topic, habit or frame can have.

/// mica's label hues, or none.
pub const HUES: [&str; 10] = [
    "blue", "orange", "teal", "amber", "purple", "pink", "green", "red", "gray", "none",
];

/// One of [`HUES`], in any case, as slate keeps it.
pub fn hue(name: &str) -> String {
    match name.to_ascii_lowercase() {
        n if n == "none" => String::new(),
        n => n,
    }
}
