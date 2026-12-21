use gpui::{Hsla, Rgba};

/// The WCAG contrast ratio of two opaque colors, from 1 (the same) to 21 (black on white).
pub fn contrast(one: Hsla, other: Hsla) -> f32 {
    let (one, other) = (luminance(one), luminance(other));
    let (light, dark) = if one > other {
        (one, other)
    } else {
        (other, one)
    };
    (light + 0.05) / (dark + 0.05)
}

/// Relative luminance as WCAG defines it.
fn luminance(color: Hsla) -> f32 {
    let Rgba { r, g, b, .. } = Rgba::from(color);
    let linear = |channel: f32| {
        if channel <= 0.040_45 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_on_white_is_the_most_and_a_color_on_itself_the_least() {
        assert!((contrast(gpui::black(), gpui::white()) - 21.).abs() < 0.01);
        assert!((contrast(gpui::white(), gpui::black()) - 21.).abs() < 0.01);
        assert!((contrast(gpui::red(), gpui::red()) - 1.).abs() < 0.001);
    }
}
