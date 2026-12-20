use gpui::Hsla;
use gpui_component::{Colorize as _, ThemeColor};

/// How much lighter or darker hover and pressed states of the accent are.
const HOVER_SHIFT: f32 = 0.08;
const ACTIVE_SHIFT: f32 = 0.16;
/// Accent behind selected text.
const SELECTION_OPACITY: f32 = 0.3;
/// Above this lightness, text on the accent is dark.
const LIGHT_ACCENT: f32 = 0.6;

/// `#rrggbb` as typed in Settings → Appearance; anything else is `None`.
pub fn parse_accent(text: &str) -> Option<Hsla> {
    let text = text.trim();
    let hex = text.strip_prefix('#')?;
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Hsla::parse_hex(text).ok()
}

/// Paints the one accent of the app: primary buttons, focus rings, links, active markers.
pub fn apply_accent(colors: &mut ThemeColor, accent: Hsla, dark: bool) {
    let (hover, active) = if dark {
        (accent.lighten(HOVER_SHIFT), accent.lighten(ACTIVE_SHIFT))
    } else {
        (accent.darken(HOVER_SHIFT), accent.darken(ACTIVE_SHIFT))
    };
    let foreground = if accent.l > LIGHT_ACCENT {
        gpui::black()
    } else {
        gpui::white()
    };
    colors.primary = accent;
    colors.primary_hover = hover;
    colors.primary_active = active;
    colors.primary_foreground = foreground;
    colors.button_primary = accent;
    colors.button_primary_hover = hover;
    colors.button_primary_active = active;
    colors.button_primary_foreground = foreground;
    colors.ring = accent;
    colors.link = accent;
    colors.link_hover = hover;
    colors.link_active = active;
    colors.list_active_border = accent;
    colors.drag_border = accent;
    colors.progress_bar = accent;
    colors.slider_bar = accent;
    colors.selection = accent.opacity(SELECTION_OPACITY);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_six_digit_hex_is_an_accent() {
        assert!(parse_accent("#2563eb").is_some());
        assert!(parse_accent(" #16A34A ").is_some());
        for bad in ["2563eb", "#2563e", "#2563ebff", "#zz63eb", "blue", ""] {
            assert!(parse_accent(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn the_accent_reaches_buttons_rings_and_links() {
        let Some(accent) = parse_accent("#16a34a") else {
            return;
        };
        let mut colors = ThemeColor::default();
        apply_accent(&mut colors, accent, false);
        assert_eq!(colors.primary, accent);
        assert_eq!(colors.button_primary, accent);
        assert_eq!(colors.ring, accent);
        assert_eq!(colors.link, accent);
        assert!(
            colors.primary_hover.l < accent.l,
            "darker on hover in light mode"
        );
        let mut dark = ThemeColor::default();
        apply_accent(&mut dark, accent, true);
        assert!(
            dark.primary_hover.l > accent.l,
            "lighter on hover in dark mode"
        );
    }
}
