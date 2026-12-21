//! The terminal font from `Settings` (family, size, ligatures, density) and the cell it gives.

use gpui::{Font, FontFeatures, Pixels, SharedString, Size, WindowTextSystem, font, px, size};
use moorline_api::settings::{DEFAULT_TERMINAL_FONT_SIZE, Density, Settings};

/// Font sizes the terminal accepts from settings.
const MIN_FONT_SIZE: f32 = 6.0;
const MAX_FONT_SIZE: f32 = 72.0;
/// Width of one cell when the font has no `m`, in font sizes.
const FALLBACK_CELL_WIDTH: f32 = 0.6;

/// How the grid text is set.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TerminalFont {
    pub family: SharedString,
    pub size: Pixels,
    pub ligatures: bool,
    /// Row height in font sizes (at least the font's own ascent + descent).
    pub line_height: f32,
    /// Padding around the grid in rems.
    pub padding_rem: f32,
}

impl TerminalFont {
    /// From settings; a family the system does not have falls back to `fallback_family`.
    pub(crate) fn from_settings(
        settings: &Settings,
        installed: &[String],
        fallback_family: &SharedString,
    ) -> Self {
        let wanted = settings.terminal_font.trim();
        let family = if installed.iter().any(|name| name == wanted) {
            SharedString::from(wanted.to_owned())
        } else {
            fallback_family.clone()
        };
        let size = if settings.terminal_font_size.is_finite() {
            settings
                .terminal_font_size
                .clamp(MIN_FONT_SIZE, MAX_FONT_SIZE)
        } else {
            DEFAULT_TERMINAL_FONT_SIZE
        };
        let (line_height, padding_rem) = match settings.density {
            Density::Compact => (1.1, 0.25),
            Density::Comfortable => (1.2, 0.5),
            Density::Spacious => (1.35, 0.75),
        };
        Self {
            family,
            size: px(size),
            ligatures: settings.ligatures,
            line_height,
            padding_rem,
        }
    }

    /// The regular face, with ligatures off when the setting says so.
    pub(crate) fn font(&self) -> Font {
        let mut font = font(self.family.clone());
        if !self.ligatures {
            font.features = FontFeatures::disable_ligatures();
        }
        font
    }

    /// The cell: the advance of `m` by the taller of the font's own height and the density
    /// line height, with the text centred in it.
    pub(crate) fn measure(&self, text_system: &WindowTextSystem) -> CellMetrics {
        let font_id = text_system.resolve_font(&self.font());
        let width = text_system
            .advance(font_id, self.size, 'm')
            .map(|advance| advance.width)
            .ok()
            .filter(|width| *width > Pixels::ZERO)
            .unwrap_or(self.size * FALLBACK_CELL_WIDTH);
        let ascent = f32::from(text_system.ascent(font_id, self.size));
        let descent = f32::from(text_system.descent(font_id, self.size)).abs();
        let x_height = f32::from(text_system.x_height(font_id, self.size));
        let height = (ascent + descent)
            .max(f32::from(self.size) * self.line_height)
            .ceil();
        let baseline = (height - ascent - descent) / 2.0 + ascent;
        CellMetrics {
            size: size(width, px(height)),
            baseline: Baseline {
                underline: px((baseline + descent * UNDERLINE_DESCENT).min(height - 2.0)),
                strikethrough: px(baseline - x_height / 2.0),
            },
        }
    }
}

/// Share of the descent the underline sits below the baseline.
const UNDERLINE_DESCENT: f32 = 0.4;

/// Decoration lines, from the top of a cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Baseline {
    pub underline: Pixels,
    pub strikethrough: Pixels,
}

/// One cell of the grid for a font.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CellMetrics {
    pub size: Size<Pixels>,
    pub baseline: Baseline,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fonts_fall_back_and_sizes_are_clamped() {
        let installed = vec!["JetBrains Mono".to_owned()];
        let fallback = SharedString::from("Consolas");
        let mut settings = Settings::default();
        let chosen = TerminalFont::from_settings(&settings, &installed, &fallback);
        assert_eq!(chosen.family.as_ref(), "JetBrains Mono");
        assert_eq!(chosen.size, px(DEFAULT_TERMINAL_FONT_SIZE));

        settings.terminal_font = "Nope Mono".to_owned();
        settings.terminal_font_size = 500.0;
        settings.density = Density::Compact;
        let chosen = TerminalFont::from_settings(&settings, &installed, &fallback);
        assert_eq!(chosen.family.as_ref(), "Consolas");
        assert_eq!(chosen.size, px(MAX_FONT_SIZE));
        assert_eq!(chosen.padding_rem, 0.25);

        settings.terminal_font_size = f32::NAN;
        let chosen = TerminalFont::from_settings(&settings, &installed, &fallback);
        assert_eq!(chosen.size, px(DEFAULT_TERMINAL_FONT_SIZE));
    }

    #[test]
    fn ligatures_off_disables_calt() {
        let settings = Settings {
            ligatures: false,
            ..Settings::default()
        };
        let chosen = TerminalFont::from_settings(&settings, &[], &SharedString::from("Mono"));
        assert_eq!(chosen.font().features.is_calt_enabled(), Some(false));
    }
}
