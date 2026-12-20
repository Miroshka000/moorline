//! What wezterm-term asks its embedder: scrollback size, protocols, paste newlines.

use wezterm_term::color::ColorPalette;
use wezterm_term::config::{NewlineCanon, TerminalConfiguration};

/// Most scrollback one terminal keeps, whatever the caller asks for: wezterm reserves room for
/// all of it up front.
pub(super) const MAX_SCROLLBACK_LINES: usize = 1_000_000;

#[derive(Debug)]
pub(super) struct TermConfig {
    scrollback_lines: usize,
}

impl TermConfig {
    pub(super) fn new(scrollback_lines: usize) -> Self {
        Self {
            scrollback_lines: scrollback_lines.min(MAX_SCROLLBACK_LINES),
        }
    }
}

impl TerminalConfiguration for TermConfig {
    fn scrollback_size(&self) -> usize {
        self.scrollback_lines
    }

    // The view resolves colours with its theme; this palette only answers OSC 4/10/11 queries
    // and is the baseline for spotting colours an app redefined.
    fn color_palette(&self) -> ColorPalette {
        ColorPalette::default()
    }

    // A pasted newline is a typed Enter. wezterm's default is CRLF on Windows, which doubles
    // every line in a remote Unix shell.
    fn canonicalize_pasted_newlines(&self) -> NewlineCanon {
        NewlineCanon::CarriageReturn
    }

    fn enable_kitty_graphics(&self) -> bool {
        true
    }

    fn enable_kitty_keyboard(&self) -> bool {
        true
    }
}
