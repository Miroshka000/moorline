use super::{apply_accent, parse_accent};
use gpui::{App, Pixels, WindowAppearance, px};
use gpui_component::{Theme, ThemeMode as ComponentMode};
use moorline_api::settings::{Density, Settings, ThemeMode};

/// The base font size of each density: every rem-based size in the UI follows it.
pub fn density_font_size(density: Density) -> Pixels {
    match density {
        Density::Compact => px(13.),
        Density::Comfortable => px(14.),
        Density::Spacious => px(16.),
    }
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
    Theme::update(cx, |theme| {
        if let Some(accent) = accent {
            apply_accent(&mut theme.colors, accent, mode.is_dark());
        }
        theme.font_size = font_size;
        if let Some(font) = settings.ui_font.as_ref().filter(|f| !f.trim().is_empty()) {
            theme.font_family = font.clone().into();
        }
        theme.mono_font_family = settings.terminal_font.clone().into();
        theme.mono_font_size = px(settings.terminal_font_size);
        theme.shadow = false;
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
}
