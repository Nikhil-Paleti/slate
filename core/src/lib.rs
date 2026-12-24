//! The parsers the slate server and the `slate` command share, so a length
//! or a date typed into one reads the same in the other. No server or
//! network code lives here.

pub mod clock;
pub mod dates;
pub mod duration;
pub mod labels;
pub mod order;
pub mod priority;
pub mod repeat;
pub mod short_id;
