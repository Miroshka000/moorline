//! The switches at the bottom of the page list: light or dark theme, English or Russian.

use crate::Gallery;
use gpui::Context;
use gpui_component::button::Button;
use gpui_component::{ActiveTheme as _, Sizable as _, Theme, ThemeMode};

/// Switches the light and the dark theme.
pub fn theme_button(cx: &mut Context<Gallery>) -> Button {
    let label = if cx.theme().is_dark() {
        "Light theme"
    } else {
        "Dark theme"
    };
    Button::new("theme")
        .small()
        .label(label)
        .on_click(|_, window, cx| {
            let mode = if cx.theme().is_dark() {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            };
            Theme::change(mode, Some(window), cx);
        })
}

/// Switches English and Russian; the page opens again in the new language.
pub fn language_button(cx: &mut Context<Gallery>) -> Button {
    let russian = rust_i18n::locale().to_string() == "ru";
    Button::new("language")
        .small()
        .label(if russian { "English" } else { "Русский" })
        .on_click(cx.listener(move |this, _, window, cx| {
            rust_i18n::set_locale(if russian { "en" } else { "ru" });
            let page = this.page;
            this.open(page, window, cx);
        }))
}
