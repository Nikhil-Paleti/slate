//! What a new row starts with when whoever makes it leaves a field out, in
//! one place, so the web app, the CLI, the API and agents make the same row.

/// A new project is under way: the web app and the CLI make them Active.
pub const PROJECT_STATUS: &str = "active";

/// A colour for a new label, steady for the same name: the web app's
/// `labelColor`, shared with the CLI through slate-core.
pub use slate_core::labels::color as label_color;
