//! moorline-ui-term: the gpui view of a terminal (package P8).
//!
//! [`TerminalView`] renders any [`moorline_api::term::TerminalModel`] and runs the shell behind
//! it: a local shell ([`TerminalSource::Local`]) or a shell on a saved host
//! ([`TerminalSource::Host`], sharing the host's SSH connection with every other tab of it).
//! Runs are shaped whole so font ligatures work; colours come from the gpui-component theme.
//! The view handles keys, IME, mouse selection and mouse reporting, search, links (only
//! `http`/`https`, after showing the URL), OSC 52 clipboard writes (after asking), rate-limited
//! notifications, multi-line paste warnings, the TUI button overlay and file drops (reported as
//! [`TerminalEvent::FilesDropped`]).
//!
//! Setup, once per app: `gpui_component::init(cx)` and [`init`] (key bindings). Create views
//! inside a tokio runtime context (`Runtime::enter`): backend calls run on that runtime. The
//! language follows `rust_i18n::set_locale`, which the app sets.

rust_i18n::i18n!("locales", fallback = "en");

mod actions;
mod cell_width;
mod cwd;
mod display_text;
mod keys;
mod links;
mod notify;
mod paste;
mod render;
mod search;
mod shell;
#[cfg(test)]
mod test_support;
mod tui;
mod view;

pub use actions::*;
pub use view::*;

/// Registers the terminal key bindings. Call once at startup, after `gpui_component::init`.
pub fn init(cx: &mut gpui::App) {
    actions::bind_keys(cx);
}
