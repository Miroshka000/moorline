//! [`TerminalView`]: the gpui entity, its shell, input handling and what floats over the grid.

mod clipboard;
mod drop;
mod error_words;
mod event;
mod frame_prep;
mod ime;
mod keyboard;
mod lifecycle;
mod links;
mod loops;
mod mouse;
mod output;
mod prompt;
mod prompt_bar;
mod question;
mod reconnect;
mod render;
mod scroll;
mod scroll_glide;
mod search;
mod search_bar;
mod search_run;
mod selection;
mod source;
mod state;
mod state_bar;
mod terminal_view;
mod text_button;
mod theme_colours;
mod tui_bar;
mod view_api;

pub use event::*;
pub use source::*;
pub use terminal_view::*;

use links::HoveredLink;
use prompt::Prompt;
use search::SearchBar;
use selection::SelectionDrag;

#[cfg(test)]
mod tests;
