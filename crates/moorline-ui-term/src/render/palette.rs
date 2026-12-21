//! Terminal colours from the gpui-component theme: the 16 ANSI colours map onto the theme's
//! base colours, 16–255 are the standard xterm cube and grey ramp, true colour passes through.

use gpui::{Hsla, Rgba};
use gpui_component::Theme;
use moorline_api::term::TermColor;

/// Everything the grid paints with, resolved from one theme.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TermPalette {
    pub foreground: Hsla,
    pub background: Hsla,
    pub cursor: Hsla,
    pub selection: Hsla,
    pub search_match: Hsla,
    pub search_current: Hsla,
    pub scrollbar: Hsla,
    pub drop_target: Hsla,
    pub drop_border: Hsla,
    ansi: [Hsla; 16],
}

/// Alpha of search highlights painted over the cells.
const MATCH_ALPHA: f32 = 0.3;
const CURRENT_MATCH_ALPHA: f32 = 0.65;

impl TermPalette {
    pub(crate) fn from_theme(theme: &Theme) -> Self {
        let fg = theme.foreground;
        let bg = theme.background;
        let mix = |amount: f32| bg.blend(fg.opacity(amount));
        // Black and white follow the theme's own ends; light themes keep "white" readable.
        let (black, bright_black, white, bright_white) = if theme.is_dark() {
            (mix(0.22), theme.muted_foreground, mix(0.8), fg)
        } else {
            (fg, theme.muted_foreground, mix(0.55), mix(0.4))
        };
        Self {
            foreground: fg,
            background: bg,
            cursor: theme.caret,
            selection: theme.selection,
            search_match: theme.warning.opacity(MATCH_ALPHA),
            search_current: theme.warning.opacity(CURRENT_MATCH_ALPHA),
            scrollbar: theme.scrollbar_thumb,
            drop_target: theme.drop_target,
            drop_border: theme.drag_border,
            ansi: [
                black,
                theme.red,
                theme.green,
                theme.yellow,
                theme.blue,
                theme.magenta,
                theme.cyan,
                white,
                bright_black,
                theme.red_light,
                theme.green_light,
                theme.yellow_light,
                theme.blue_light,
                theme.magenta_light,
                theme.cyan_light,
                bright_white,
            ],
        }
    }

    /// The colour `color` paints with; `Default` means `default` (the fg or bg of the theme).
    pub(crate) fn color(&self, color: TermColor, default: Hsla) -> Hsla {
        match color {
            TermColor::Default => default,
            TermColor::Indexed(index) => self
                .ansi
                .get(usize::from(index))
                .copied()
                .unwrap_or_else(|| xterm_color(index).into()),
            TermColor::Rgb(r, g, b) => rgb_bytes(r, g, b).into(),
        }
    }
}

/// xterm's colours 16–255: a 6×6×6 cube, then 24 greys. Indexes below 16 map to black.
pub(crate) fn xterm_color(index: u8) -> Rgba {
    const CUBE_LEVELS: [u8; 6] = [0, 0x5f, 0x87, 0xaf, 0xd7, 0xff];
    match index {
        16..=231 => {
            let n = index - 16;
            rgb_bytes(
                CUBE_LEVELS[usize::from(n / 36)],
                CUBE_LEVELS[usize::from(n / 6 % 6)],
                CUBE_LEVELS[usize::from(n % 6)],
            )
        }
        232..=255 => {
            let level = 8 + (index - 232) * 10;
            rgb_bytes(level, level, level)
        }
        _ => rgb_bytes(0, 0, 0),
    }
}

fn rgb_bytes(r: u8, g: u8, b: u8) -> Rgba {
    Rgba {
        r: f32::from(r) / 255.0,
        g: f32::from(g) / 255.0,
        b: f32::from(b) / 255.0,
        a: 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(color: Rgba) -> (u8, u8, u8) {
        let byte = |c: f32| (c * 255.0).round() as u8;
        (byte(color.r), byte(color.g), byte(color.b))
    }

    #[test]
    fn xterm_cube_and_greys() {
        assert_eq!(bytes(xterm_color(16)), (0, 0, 0));
        assert_eq!(bytes(xterm_color(196)), (0xff, 0, 0));
        assert_eq!(bytes(xterm_color(21)), (0, 0, 0xff));
        assert_eq!(bytes(xterm_color(231)), (0xff, 0xff, 0xff));
        assert_eq!(bytes(xterm_color(232)), (8, 8, 8));
        assert_eq!(bytes(xterm_color(255)), (0xee, 0xee, 0xee));
    }

    #[test]
    fn ansi_colours_come_from_the_theme() {
        let theme = Theme::default();
        let palette = TermPalette::from_theme(&theme);
        assert_eq!(
            palette.color(TermColor::Indexed(1), palette.foreground),
            theme.red
        );
        assert_eq!(
            palette.color(TermColor::Indexed(12), palette.foreground),
            theme.blue_light
        );
        assert_eq!(
            palette.color(TermColor::Default, palette.background),
            theme.background
        );
        let orange: Hsla = rgb_bytes(255, 128, 0).into();
        assert_eq!(
            palette.color(TermColor::Rgb(255, 128, 0), palette.foreground),
            orange
        );
        let cube: Hsla = xterm_color(100).into();
        assert_eq!(
            palette.color(TermColor::Indexed(100), palette.foreground),
            cube
        );
    }
}
