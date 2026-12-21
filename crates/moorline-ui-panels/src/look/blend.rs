use gpui::Hsla;
use gpui_component::Colorize as _;

/// The color `share` of the way from `from` to `to`, as the eye sees it. A color that cannot be
/// seen only lends its transparency: fading in never passes through gray.
pub fn blend(from: Hsla, to: Hsla, share: f32) -> Hsla {
    let share = share.clamp(0., 1.);
    let alpha = from.a + (to.a - from.a) * share;
    if from.a <= 0. {
        return Hsla { a: alpha, ..to };
    }
    if to.a <= 0. {
        return Hsla { a: alpha, ..from };
    }
    if share <= 0. {
        return from;
    }
    if share >= 1. {
        return to;
    }
    to.mix_oklab(from, share)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{black, blue, white};

    #[test]
    fn a_blend_starts_and_ends_exactly() {
        assert_eq!(blend(black(), white(), 0.), black());
        assert_eq!(blend(black(), white(), 1.), white());
        let middle = blend(black(), white(), 0.5);
        assert!((0.3..0.7).contains(&middle.l), "{middle:?}");
    }

    #[test]
    fn an_invisible_color_does_not_stain() {
        let half = blend(white().opacity(0.), blue(), 0.5);
        assert_eq!((half.h, half.s, half.l), (blue().h, blue().s, blue().l));
        assert_eq!(half.a, 0.5);
        assert_eq!(blend(blue(), black().opacity(0.), 1.).a, 0.);
    }
}
