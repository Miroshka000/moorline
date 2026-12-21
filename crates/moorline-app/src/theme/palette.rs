use gpui::App;
use gpui_component::{Theme, ThemeRegistry};

/// The app's own colors, corner radii and terminal colors, in gpui-component's theme format.
const PALETTE: &str = include_str!("moorline.json");
const LIGHT: &str = "Moorline Light";
const DARK: &str = "Moorline Dark";

/// Makes Moorline's two themes the light and the dark one of gpui-component, so everything drawn
/// with its theme (our views and its components) takes the colors from `moorline.json`.
/// [`super::apply_appearance`] then loads the one the settings ask for.
pub fn install_palette(cx: &mut App) {
    if let Err(error) = ThemeRegistry::global_mut(cx).load_themes_from_str(PALETTE) {
        tracing::error!(%error, "moorline.json does not parse; the stock theme stays");
        return;
    }
    let themes = ThemeRegistry::global(cx).themes();
    let (Some(light), Some(dark)) = (themes.get(LIGHT).cloned(), themes.get(DARK).cloned()) else {
        tracing::error!("moorline.json lacks a theme; the stock ones stay");
        return;
    };
    Theme::update(cx, |theme| {
        theme.light_theme = light;
        theme.dark_theme = dark;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Hsla, TestAppContext};
    use gpui_component::ThemeMode;
    use moorline_ui_panels::look::contrast;

    /// WCAG 2.2 AA for text and for marks that carry a state.
    const TEXT: f32 = 4.5;
    const MARK: f32 = 3.0;

    /// Runs `check` on both themes as the app applies them.
    fn in_both_themes(cx: &mut TestAppContext, check: impl Fn(&str, &Theme)) {
        cx.update(|cx| {
            gpui_component::init(cx);
            install_palette(cx);
            for (name, mode) in [(LIGHT, ThemeMode::Light), (DARK, ThemeMode::Dark)] {
                Theme::change(mode, None, cx);
                let theme = Theme::global(cx);
                assert_eq!(theme.theme_name().as_ref(), name);
                check(name, theme);
            }
        });
    }

    fn at_least(limit: f32, what: &str, theme: &str, ink: Hsla, paper: Hsla) {
        let ratio = contrast(ink, paper);
        assert!(
            ratio >= limit,
            "{what} in {theme}: {ratio:.2}, needs {limit}"
        );
    }

    #[gpui::test]
    fn every_text_color_reads_on_every_surface(cx: &mut TestAppContext) {
        in_both_themes(cx, |name, theme| {
            let surfaces = [theme.background, theme.sidebar, theme.popover, theme.muted];
            let inks = [
                ("text", theme.foreground),
                ("secondary text", theme.muted_foreground),
                ("links", theme.link),
                ("success", theme.success),
                ("warnings", theme.warning),
                ("errors", theme.danger),
            ];
            for paper in surfaces {
                for (what, ink) in inks {
                    at_least(TEXT, what, name, ink, paper);
                }
            }
        });
    }

    #[gpui::test]
    fn buttons_fields_and_the_caret_are_visible(cx: &mut TestAppContext) {
        in_both_themes(cx, |name, theme| {
            let (white, page) = (theme.primary_foreground, theme.background);
            at_least(TEXT, "the main button", name, white, theme.primary);
            at_least(
                TEXT,
                "a pressed main button",
                name,
                white,
                theme.primary_active,
            );
            at_least(TEXT, "the delete button", name, white, theme.button_danger);
            at_least(MARK, "the focus border", name, theme.ring, page);
            at_least(MARK, "the caret", name, theme.caret, page);
            // Soft on purpose; the focused field has the border above.
            at_least(1.6, "a field's border", name, theme.input, page);
        });
    }

    #[gpui::test]
    fn terminal_colors_read_on_the_terminal(cx: &mut TestAppContext) {
        in_both_themes(cx, |name, theme| {
            let page = theme.background;
            for ink in [
                theme.red,
                theme.green,
                theme.yellow,
                theme.blue,
                theme.magenta,
                theme.cyan,
            ] {
                at_least(TEXT, "an ANSI color", name, ink, page);
            }
            for ink in [
                theme.red_light,
                theme.green_light,
                theme.yellow_light,
                theme.blue_light,
                theme.magenta_light,
                theme.cyan_light,
            ] {
                at_least(MARK, "a bright ANSI color", name, ink, page);
            }
        });
    }
}
