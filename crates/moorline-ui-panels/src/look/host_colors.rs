use rust_i18n::t;

/// A color offered for a host: how it is stored and the key of its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostColor {
    /// `#rrggbb`, as `HostAppearance::color` keeps it.
    pub hex: &'static str,
    name: &'static str,
}

impl HostColor {
    /// The color's name in the interface language.
    pub fn name(&self) -> String {
        t!(self.name).into_owned()
    }
}

const fn color(hex: &'static str, name: &'static str) -> HostColor {
    HostColor { hex, name }
}

/// The colors a host can be given with one click. Each one reads as a thin line on the light and
/// on the dark theme, and they stay apart from each other.
pub const HOST_COLORS: [HostColor; 8] = [
    color("#e5484d", "colors.red"),
    color("#dd6b20", "colors.orange"),
    color("#b08200", "colors.yellow"),
    color("#2f9e57", "colors.green"),
    color("#12908a", "colors.teal"),
    color("#3b7df0", "colors.blue"),
    color("#8f5fe8", "colors.violet"),
    color("#d6409f", "colors.pink"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::contrast;
    use gpui::Hsla;
    use gpui_component::Colorize as _;

    /// WCAG 2.2 AA for a mark that carries meaning.
    const MARK: f32 = 3.0;

    #[test]
    fn every_color_shows_on_both_themes() {
        for paper in ["#ffffff", "#f3f5f8", "#0f1114", "#15181c"] {
            let paper = Hsla::parse_hex(paper).expect("a valid color");
            for color in HOST_COLORS {
                let line = Hsla::parse_hex(color.hex).expect("a valid color");
                let ratio = contrast(line, paper);
                assert!(ratio >= MARK, "{} on {paper:?}: {ratio:.2}", color.hex);
            }
        }
    }

    #[test]
    fn every_color_has_a_name_in_both_languages() {
        for color in HOST_COLORS {
            for locale in ["en", "ru"] {
                let name = t!(color.name, locale = locale);
                assert!(!name.contains("colors."), "{} in {locale}", color.name);
            }
        }
    }
}
