//! The window's root view, the strip on top of the window and the crossing between the unlock
//! screen and the workspace.

mod app_shell;
mod crossing;
mod shell_render;
mod voyage;
mod window_buttons;
mod window_strip;

pub use app_shell::*;
pub use crossing::*;
pub use voyage::*;
pub use window_buttons::*;
pub use window_strip::*;
