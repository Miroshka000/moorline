//! [`WeztermTerminal`]: `TerminalModel` on wezterm-term, and its factory.
//!
//! Rows crossing the API are viewport rows (`moorline_api::term`); inside, everything is kept in
//! wezterm's stable row indices, which do not change when output scrolls.

mod alerts;
mod colors;
mod command_line;
mod config;
mod csi_cache;
mod events;
mod factory;
mod feed;
mod image_cache;
mod images;
mod input;
mod kitty_guard;
mod kitty_keys;
mod model;
mod output_parser;
mod replies;
mod runs;
mod search;
mod selection;
mod signals;
mod terminal_model;
mod text;
mod viewport;
mod zones;

#[cfg(test)]
mod tests;

pub use factory::WeztermTerminals;
pub use model::WeztermTerminal;
