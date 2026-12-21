//! Links in the terminal: OSC 8 hyperlinks and plain URLs, and what a click may open.

mod detect;
mod line_text;
mod link_target;

pub(crate) use detect::*;
pub(crate) use line_text::*;
pub(crate) use link_target::*;
