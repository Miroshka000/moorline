use gpui::Hsla;
use gpui_component::{Colorize as _, Theme};

/// The plate, the sail, its folded corner and the hull, as in the icon.
const PLATE: &str = "#0B63EC";
const SAIL: &str = "#FCF7F0";
const FOLD: &str = "#70D2FC";
const HULL: &str = "#FFFFFF";
/// The water is this much darker than the plate.
const WATER_SHADE: f32 = 0.18;
/// The fold on a plate of another color is this much of the way from the plate to the sail.
const FOLD_SHARE: f32 = 0.55;

/// The colors of the icon. The plate is the app's accent; when the user picks another accent the
/// folded corner follows it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BrandColors {
    pub plate: Hsla,
    /// Text on the plate.
    pub on_plate: Hsla,
    pub sail: Hsla,
    pub fold: Hsla,
    pub hull: Hsla,
    /// The sea the boat stands in on the unlock screen.
    pub water: Hsla,
}

impl BrandColors {
    /// The plate of the icon itself, whatever accent is chosen.
    pub fn own_plate() -> Hsla {
        constant(PLATE)
    }

    /// The colors on `theme`'s accent.
    pub fn of(theme: &Theme) -> Self {
        let plate = theme.primary;
        let sail = constant(SAIL);
        let fold = if plate == constant(PLATE) {
            constant(FOLD)
        } else {
            plate.mix(sail, 1. - FOLD_SHARE)
        };
        Self {
            plate,
            on_plate: theme.primary_foreground,
            sail,
            fold,
            hull: constant(HULL),
            water: plate.darken(WATER_SHADE),
        }
    }
}

/// One of the constants above; they are valid colors (see the tests).
fn constant(hex: &str) -> Hsla {
    Hsla::parse_hex(hex).unwrap_or(gpui::white())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::install_palette;
    use gpui::TestAppContext;

    #[test]
    fn the_constants_are_colors() {
        for hex in [PLATE, SAIL, FOLD, HULL] {
            assert!(Hsla::parse_hex(hex).is_ok(), "{hex}");
        }
    }

    #[gpui::test]
    fn the_plate_is_the_accent_of_both_themes(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            install_palette(cx);
            for mode in [
                gpui_component::ThemeMode::Light,
                gpui_component::ThemeMode::Dark,
            ] {
                Theme::change(mode, None, cx);
                let colors = BrandColors::of(Theme::global(cx));
                assert_eq!(colors.plate, constant(PLATE));
                assert_eq!(colors.fold, constant(FOLD));
            }
            Theme::update(cx, |theme| theme.colors.primary = gpui::green());
            let colors = BrandColors::of(Theme::global(cx));
            assert_ne!(colors.fold, constant(FOLD), "the fold follows the accent");
        });
    }
}
