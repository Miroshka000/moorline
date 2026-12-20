//! The colours one styled run paints with.

use super::TermPalette;
use gpui::Hsla;
use moorline_api::term::{StyledRun, TermColor};

/// Alpha of dim (SGR 2) text.
const DIM_ALPHA: f32 = 0.6;

/// The colours a run paints with once inverse, dim and invisible are applied.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RunColors {
    pub foreground: Hsla,
    /// `None`: the terminal background shows through.
    pub background: Option<Hsla>,
}

impl RunColors {
    pub(crate) fn resolve(run: &StyledRun, palette: &TermPalette) -> Self {
        let mut fg = palette.color(run.fg, palette.foreground);
        let mut bg =
            (run.bg != TermColor::Default).then(|| palette.color(run.bg, palette.background));
        if run.attrs.inverse {
            let swapped = bg.unwrap_or(palette.background);
            bg = Some(fg);
            fg = swapped;
        }
        if run.attrs.dim {
            fg = fg.opacity(DIM_ALPHA);
        }
        Self {
            foreground: fg,
            background: bg,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::run;
    use gpui_component::Theme;

    #[test]
    fn inverse_swaps_and_default_background_stays_unpainted() {
        let palette = TermPalette::from_theme(&Theme::default());
        let plain = run(0, "a");
        assert_eq!(
            RunColors::resolve(&plain, &palette),
            RunColors {
                foreground: palette.foreground,
                background: None
            }
        );
        let mut inverse = run(0, "a");
        inverse.attrs.inverse = true;
        assert_eq!(
            RunColors::resolve(&inverse, &palette),
            RunColors {
                foreground: palette.background,
                background: Some(palette.foreground)
            }
        );
        let mut red_on_blue = run(0, "a");
        red_on_blue.fg = TermColor::Indexed(1);
        red_on_blue.bg = TermColor::Indexed(4);
        red_on_blue.attrs.inverse = true;
        let colors = RunColors::resolve(&red_on_blue, &palette);
        assert_eq!(
            colors.foreground,
            palette.color(TermColor::Indexed(4), palette.foreground)
        );
        assert_eq!(
            colors.background,
            Some(palette.color(TermColor::Indexed(1), palette.foreground))
        );
    }
}
