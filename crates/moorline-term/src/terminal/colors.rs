//! wezterm colours as `TermColor`. Indexed colours stay indexed, so the view's theme resolves
//! them, unless the app redefined one (OSC 4): then the app's RGB wins.

use moorline_api::term::TermColor;
use wezterm_term::color::{ColorAttribute, ColorPalette, SrgbaTuple};

const PALETTE_SIZE: usize = 256;

pub(super) struct Palette {
    overrides: Box<[Option<(u8, u8, u8)>; PALETTE_SIZE]>,
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            overrides: Box::new([None; PALETTE_SIZE]),
        }
    }
}

impl Palette {
    pub(super) fn color(&self, color: ColorAttribute) -> TermColor {
        match color {
            ColorAttribute::Default => TermColor::Default,
            ColorAttribute::PaletteIndex(index) => match self.overrides[usize::from(index)] {
                Some((r, g, b)) => TermColor::Rgb(r, g, b),
                None => TermColor::Indexed(index),
            },
            ColorAttribute::TrueColorWithPaletteFallback(rgba, _)
            | ColorAttribute::TrueColorWithDefaultFallback(rgba) => {
                let (r, g, b) = rgb(rgba);
                TermColor::Rgb(r, g, b)
            }
        }
    }

    /// `None` when the underline takes the text colour.
    pub(super) fn underline(&self, color: ColorAttribute) -> Option<TermColor> {
        match color {
            ColorAttribute::Default => None,
            color => Some(self.color(color)),
        }
    }

    /// Picks up colours the app redefined (OSC 4) or reset (OSC 104); `true` if any changed.
    pub(super) fn refresh(&mut self, current: &ColorPalette, configured: &ColorPalette) -> bool {
        let mut changed = false;
        for (index, slot) in self.overrides.iter_mut().enumerate() {
            let now = current.colors.0[index];
            let value = (now != configured.colors.0[index]).then(|| rgb(now));
            changed |= *slot != value;
            *slot = value;
        }
        changed
    }
}

fn rgb(color: SrgbaTuple) -> (u8, u8, u8) {
    // Rounding, not truncation: wezterm stores 8-bit channels as `c / 255.0`.
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    (channel(color.0), channel(color.1), channel(color.2))
}
