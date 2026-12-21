use super::{apply_accent, mono_family, parse_accent, ui_family};
use gpui::{Anchor, App, Pixels, WindowAppearance, px};
use gpui_component::{Theme, ThemeMode as ComponentMode};
use moorline_api::settings::{Density, Settings, ThemeMode};

/// How far above the window's lower edge messages stand: the status line and a little air.
const MESSAGE_BOTTOM: Pixels = px(38.);
/// The family gpui resolves to the system's interface font on every OS.
const SYSTEM_UI_FONT: &str = ".SystemUIFont";
/// Body text is `text_sm`, seven eighths of a rem; captions are `text_xs`, three quarters.
const BODY_PER_REM: f32 = 0.875;

/// The rem of each density, which every size in the UI follows. It is chosen so that body text
/// comes out in whole pixels (13, 14 or 16): fractional sizes blur.
pub fn density_font_size(density: Density) -> Pixels {
    let body = match density {
        Density::Compact => 13.,
        Density::Comfortable => 14.,
        Density::Spacious => 16.,
    };
    px(body / BODY_PER_REM)
}

/// Light or dark for the setting, asking the system when it says "system".
pub fn effective_mode(theme: ThemeMode, system: WindowAppearance) -> ComponentMode {
    match theme {
        ThemeMode::Light => ComponentMode::Light,
        ThemeMode::Dark => ComponentMode::Dark,
        ThemeMode::System => system.into(),
    }
}

/// Applies the look from `settings.toml` to the gpui-component theme every view draws with.
pub fn apply_appearance(settings: &Settings, cx: &mut App) {
    let mode = effective_mode(settings.theme, cx.window_appearance());
    // Reloads the mode's own palette, so a cleared accent goes back to the theme's; the edits
    // below must come after it.
    Theme::change(mode, None, cx);
    let accent = settings.accent.as_deref().and_then(parse_accent);
    let font_size = density_font_size(settings.density);
    let ui_font = ui_family(settings.ui_font.as_deref(), cx);
    let mono_font = mono_family(&settings.terminal_font, cx);
    Theme::update(cx, |theme| {
        if let Some(accent) = accent {
            apply_accent(&mut theme.colors, accent);
        }
        theme.font_size = font_size;
        theme.font_family = ui_font.unwrap_or_else(|| SYSTEM_UI_FONT.into());
        theme.mono_font_family = mono_font;
        theme.mono_font_size = px(settings.terminal_font_size);
        // Focus shows as a colored border, without the soft halo around the field.
        theme.focus_ring = false;
        // Messages come up above the status line, not over the tabs and the title of a page.
        theme.notification.placement = Anchor::BottomRight;
        theme.notification.margins.bottom = MESSAGE_BOTTOM;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_follows_the_window_appearance() {
        assert_eq!(
            effective_mode(ThemeMode::System, WindowAppearance::Dark),
            ComponentMode::Dark
        );
        assert_eq!(
            effective_mode(ThemeMode::Light, WindowAppearance::Dark),
            ComponentMode::Light
        );
        assert_eq!(
            effective_mode(ThemeMode::Dark, WindowAppearance::Light),
            ComponentMode::Dark
        );
    }

    #[test]
    fn denser_layouts_use_smaller_type() {
        assert!(density_font_size(Density::Compact) < density_font_size(Density::Comfortable));
        assert!(density_font_size(Density::Comfortable) < density_font_size(Density::Spacious));
    }

    #[test]
    fn body_text_is_whole_pixels_in_every_density() {
        for density in [Density::Compact, Density::Comfortable, Density::Spacious] {
            let body = f32::from(density_font_size(density)) * BODY_PER_REM;
            assert!((body - body.round()).abs() < 0.001, "{density:?}: {body}");
        }
        let caption = f32::from(density_font_size(Density::Comfortable)) * 0.75;
        assert_eq!(caption, 12.);
    }
}
