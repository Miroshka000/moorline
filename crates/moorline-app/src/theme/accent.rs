use gpui::Hsla;
use gpui_component::{Colorize as _, ThemeColor};
use moorline_ui_panels::look::contrast;
pub use moorline_ui_panels::look::parse_color as parse_accent;

/// How much lighter or darker hover and pressed states of the accent are.
const HOVER_SHIFT: f32 = 0.08;
const ACTIVE_SHIFT: f32 = 0.16;
/// Accent behind selected text.
const SELECTION_OPACITY: f32 = 0.3;
/// Accent behind a selected row and behind a place that takes a drop.
const ROW_OPACITY: f32 = 0.18;
/// Lines and text in the accent stand out from the page at least this much (WCAG AA).
const INK_CONTRAST: f32 = 4.5;
/// Steps from the accent itself to white or black while looking for its readable shade.
const INK_STEPS: usize = 20;

/// Paints the one accent of the app: main buttons and the connect plate with the accent itself,
/// focus borders, links and active markers with the shade of it that reads on the page.
pub fn apply_accent(colors: &mut ThemeColor, accent: Hsla) {
    let page = colors.background;
    let on_dark = contrast(page, gpui::white()) > contrast(page, gpui::black());
    let shade = |by: f32| {
        if on_dark {
            accent.lighten(by)
        } else {
            accent.darken(by)
        }
    };
    let (hover, active) = (shade(HOVER_SHIFT), shade(ACTIVE_SHIFT));
    let foreground = readable_on(accent);
    colors.primary = accent;
    colors.primary_hover = hover;
    colors.primary_active = active;
    colors.primary_foreground = foreground;
    colors.button_primary = accent;
    colors.button_primary_hover = hover;
    colors.button_primary_active = active;
    colors.button_primary_foreground = foreground;
    let ink = accent_ink(accent, page);
    colors.ring = ink;
    colors.link = ink;
    colors.link_hover = ink;
    colors.link_active = ink;
    colors.list_active_border = ink;
    colors.drag_border = ink;
    colors.progress_bar = ink;
    colors.slider_bar = ink;
    colors.selection = accent.opacity(SELECTION_OPACITY);
    colors.list_active = accent.opacity(ROW_OPACITY);
    colors.drop_target = accent.opacity(ROW_OPACITY);
}

/// Black or white, whichever reads better on `color`.
pub fn readable_on(color: Hsla) -> Hsla {
    if contrast(color, gpui::white()) >= contrast(color, gpui::black()) {
        gpui::white()
    } else {
        gpui::black()
    }
}

/// `accent`, moved towards white or black until it reads on `page`.
fn accent_ink(accent: Hsla, page: Hsla) -> Hsla {
    let towards = readable_on(page).l;
    (0..=INK_STEPS)
        .map(|step| {
            let share = step as f32 / INK_STEPS as f32;
            Hsla {
                l: accent.l + (towards - accent.l) * share,
                ..accent
            }
        })
        .find(|ink| contrast(*ink, page) >= INK_CONTRAST)
        .unwrap_or_else(|| readable_on(page))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(color: Hsla) -> ThemeColor {
        let mut colors = ThemeColor::default();
        colors.background = color;
        colors
    }

    #[test]
    fn the_accent_reaches_buttons_borders_and_links() {
        let accent = parse_accent("#16a34a").expect("a valid accent");
        let mut light = page(gpui::white());
        apply_accent(&mut light, accent);
        assert_eq!(light.primary, accent);
        assert_eq!(light.button_primary, accent);
        assert_eq!(light.ring, light.link);
        assert!(light.primary_hover.l < accent.l, "darker on hover on white");
        let mut dark = page(gpui::black());
        apply_accent(&mut dark, accent);
        assert!(dark.primary_hover.l > accent.l, "lighter on hover on black");
    }

    #[test]
    fn links_and_borders_read_whatever_the_accent_is() {
        for paper in [gpui::white(), gpui::black()] {
            for accent in ["#0b63ec", "#ffe600", "#101010", "#fafafa", "#c2311f"] {
                let mut colors = page(paper);
                apply_accent(&mut colors, parse_accent(accent).expect("a valid accent"));
                let ratio = contrast(colors.link, paper);
                assert!(ratio >= INK_CONTRAST, "{accent} on {paper:?}: {ratio}");
            }
        }
    }

    #[test]
    fn text_on_the_accent_is_the_one_that_reads() {
        let on = |accent: &str| readable_on(parse_accent(accent).expect("a valid accent"));
        assert_eq!(on("#0b63ec"), gpui::white());
        assert_eq!(on("#ffe600"), gpui::black());
    }
}
