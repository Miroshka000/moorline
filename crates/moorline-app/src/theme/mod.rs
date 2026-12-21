//! The look: light/dark, one accent, density, fonts and the UI language, applied to the
//! gpui-component theme that every view (also those of the UI crates) draws with.

mod accent;
mod appearance;
mod language;
#[cfg(test)]
mod locale_check;

pub use accent::*;
pub use appearance::*;
pub use language::*;
