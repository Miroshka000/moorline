//! Light and dark themes, the accent, density and fonts on top of gpui-component's theme; the
//! UI language; the icons the app ships.

mod accent;
mod app_assets;
mod appearance;
mod language;
#[cfg(test)]
mod locale_check;

pub use accent::*;
pub use app_assets::*;
pub use appearance::*;
pub use language::*;
