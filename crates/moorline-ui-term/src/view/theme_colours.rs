//! The theme's default colours told to the model, so that programs asking for them (OSC 10/11/12:
//! vim's `background`, bat, delta, fzf) pick their light or dark scheme by the theme rather than
//! wezterm's dark palette (TERM-2). `moorline-api` has no way yet to hand the model a palette
//! (`docs/interface-requests/R3-term.md`), so the view sends the same OSC sequences an app would
//! send to set those colours. The model draws default colours with the view's theme either way,
//! so nothing on screen changes.

use super::TerminalView;
use crate::render::TermPalette;
use gpui::{Hsla, Rgba};

/// Default foreground, background and cursor colours as 8-bit RGB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ThemeColours {
    foreground: [u8; 3],
    background: [u8; 3],
    cursor: [u8; 3],
}

impl ThemeColours {
    pub(super) fn of(palette: &TermPalette) -> Self {
        Self {
            foreground: rgb(palette.foreground),
            background: rgb(palette.background),
            cursor: rgb(palette.cursor),
        }
    }

    /// OSC 10, 11 and 12 setting the colours, each ended by ST.
    pub(super) fn sequences(&self) -> Vec<u8> {
        [
            (10, self.foreground),
            (11, self.background),
            (12, self.cursor),
        ]
        .iter()
        .map(|(code, colour)| format!("\x1b]{code};{}\x1b\\", x_colour(*colour)))
        .collect::<String>()
        .into_bytes()
    }
}

impl TerminalView {
    /// Tells the model the theme's colours, unless it was told these already.
    ///
    /// Called before the shell starts and then only when the theme changes, so the sequences
    /// rarely land between two pieces of a sequence the remote split across reads.
    pub(super) fn report_theme_colours(&mut self, palette: &TermPalette) {
        let colours = ThemeColours::of(palette);
        if self.draw.theme_colours == Some(colours) {
            return;
        }
        self.draw.theme_colours = Some(colours);
        // Setting colours makes no reply, so there is nothing to send back.
        let reply = self.model.advance(&colours.sequences());
        if !reply.is_empty() {
            tracing::debug!(
                bytes = reply.len(),
                "unexpected reply to theme colours dropped"
            );
        }
    }
}

fn rgb(colour: Hsla) -> [u8; 3] {
    let colour = Rgba::from(colour);
    // Rounding to the nearest step, like the inverse of `byte / 255`.
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    [channel(colour.r), channel(colour.g), channel(colour.b)]
}

/// XParseColor's `rgb:rrrr/gggg/bbbb`, the form xterm itself answers with.
fn x_colour([r, g, b]: [u8; 3]) -> String {
    format!("rgb:{r:02x}{r:02x}/{g:02x}{g:02x}/{b:02x}{b:02x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequences_set_foreground_background_and_cursor() {
        let colours = ThemeColours {
            foreground: [0x10, 0x20, 0x30],
            background: [0xfa, 0xf9, 0xf8],
            cursor: [0, 1, 0xff],
        };
        assert_eq!(
            String::from_utf8(colours.sequences()).unwrap(),
            "\x1b]10;rgb:1010/2020/3030\x1b\\\x1b]11;rgb:fafa/f9f9/f8f8\x1b\\\
             \x1b]12;rgb:0000/0101/ffff\x1b\\"
        );
    }

    #[test]
    fn theme_colours_round_to_bytes() {
        assert_eq!(rgb(gpui::white()), [0xff, 0xff, 0xff]);
        assert_eq!(rgb(gpui::black()), [0, 0, 0]);
        let orange: Hsla = Rgba {
            r: 1.0,
            g: 128.0 / 255.0,
            b: 0.0,
            a: 1.0,
        }
        .into();
        assert_eq!(rgb(orange), [0xff, 0x80, 0]);
    }
}
