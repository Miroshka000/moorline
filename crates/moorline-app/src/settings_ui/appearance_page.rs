use super::{
    CommitField, density_from_key, density_key, density_options, language_from_key, language_key,
    language_options, theme_from_key, theme_key, theme_options, tui_problems_group,
};
use crate::confirm::show_error;
use crate::prefs::Prefs;
use crate::theme::parse_accent;
use gpui::{AppContext as _, Context, Entity, SharedString, Window};
use gpui_component::setting::{
    NumberFieldOptions, SettingField, SettingGroup, SettingItem, SettingPage,
};
use rust_i18n::t;

/// Terminal font sizes the field accepts.
const TERMINAL_FONT_SIZES: (f64, f64) = (8., 32.);

/// The text fields of the appearance page; they apply on Enter or blur.
pub struct AppearanceFields {
    pub accent: Entity<CommitField>,
    pub ui_font: Entity<CommitField>,
    pub terminal_font: Entity<CommitField>,
}

impl AppearanceFields {
    /// The accent and font fields.
    pub fn new<V: 'static>(window: &mut Window, cx: &mut Context<V>) -> Self {
        Self {
            accent: cx.new(|cx| {
                CommitField::new(
                    "#2563eb".to_owned(),
                    |value, _, cx| set_accent(value, cx),
                    window,
                    cx,
                )
            }),
            ui_font: cx.new(|cx| {
                CommitField::new(
                    t!("settings.ui_font_system").into_owned(),
                    |value, _, cx| {
                        let font = Some(value.trim().to_owned()).filter(|f| !f.is_empty());
                        Prefs::update_settings(cx, move |s| s.ui_font = font.clone());
                    },
                    window,
                    cx,
                )
            }),
            terminal_font: cx.new(|cx| {
                CommitField::new(
                    moorline_api::settings::DEFAULT_TERMINAL_FONT.to_owned(),
                    |value, _, cx| {
                        let font = value.trim().to_owned();
                        if !font.is_empty() {
                            Prefs::update_settings(cx, move |s| s.terminal_font = font.clone());
                        }
                    },
                    window,
                    cx,
                )
            }),
        }
    }

    /// Shows the stored values in fields the user is not typing in.
    pub fn sync(&self, window: &mut Window, cx: &mut gpui::App) {
        let settings = Prefs::settings(cx).clone();
        let accent = settings.accent.unwrap_or_default();
        let ui_font = settings.ui_font.unwrap_or_default();
        let terminal_font = settings.terminal_font;
        self.accent
            .update(cx, |field, cx| field.show(&accent, window, cx));
        self.ui_font
            .update(cx, |field, cx| field.show(&ui_font, window, cx));
        self.terminal_font
            .update(cx, |field, cx| field.show(&terminal_font, window, cx));
    }
}

/// Theme, accent, density, fonts and language (`settings.toml`), and the TUI profile files that
/// were skipped (`tui_problems`, from `TuiProfiles::problems`).
pub fn appearance_page(fields: &AppearanceFields, tui_problems: Vec<String>) -> SettingPage {
    let page = SettingPage::new(t!("settings.appearance").into_owned())
        .group(look_group(fields))
        .group(font_group(fields));
    match tui_problems_group(tui_problems) {
        Some(group) => page.group(group),
        None => page,
    }
}

fn look_group(fields: &AppearanceFields) -> SettingGroup {
    let accent = fields.accent.clone();
    SettingGroup::new()
        .item(SettingItem::new(
            t!("settings.theme").into_owned(),
            SettingField::dropdown(
                theme_options(),
                |cx| SharedString::new_static(theme_key(Prefs::settings(cx).theme)),
                |key, cx| {
                    if let Some(theme) = theme_from_key(&key) {
                        Prefs::update_settings(cx, move |s| s.theme = theme);
                    }
                },
            ),
        ))
        .item(
            SettingItem::new(
                t!("settings.accent").into_owned(),
                SettingField::render(move |_, _, _| accent.clone()),
            )
            .description(t!("settings.accent_hint").into_owned()),
        )
        .item(SettingItem::new(
            t!("settings.density").into_owned(),
            SettingField::dropdown(
                density_options(),
                |cx| SharedString::new_static(density_key(Prefs::settings(cx).density)),
                |key, cx| {
                    if let Some(density) = density_from_key(&key) {
                        Prefs::update_settings(cx, move |s| s.density = density);
                    }
                },
            ),
        ))
        .item(SettingItem::new(
            t!("settings.language").into_owned(),
            SettingField::dropdown(
                language_options(),
                |cx| {
                    let key = language_key(Prefs::settings(cx).language.as_deref());
                    SharedString::from(key.to_owned())
                },
                |key, cx| {
                    if let Some(language) = language_from_key(&key) {
                        Prefs::update_settings(cx, move |s| s.language = language.clone());
                    }
                },
            ),
        ))
}

fn font_group(fields: &AppearanceFields) -> SettingGroup {
    let ui_font = fields.ui_font.clone();
    let terminal_font = fields.terminal_font.clone();
    SettingGroup::new()
        .title(t!("settings.fonts").into_owned())
        .item(
            SettingItem::new(
                t!("settings.ui_font").into_owned(),
                SettingField::render(move |_, _, _| ui_font.clone()),
            )
            .description(t!("settings.ui_font_hint").into_owned()),
        )
        .item(SettingItem::new(
            t!("settings.terminal_font").into_owned(),
            SettingField::render(move |_, _, _| terminal_font.clone()),
        ))
        .item(SettingItem::new(
            t!("settings.terminal_font_size").into_owned(),
            SettingField::number_input(
                NumberFieldOptions {
                    min: TERMINAL_FONT_SIZES.0,
                    max: TERMINAL_FONT_SIZES.1,
                    step: 1.,
                },
                |cx| f64::from(Prefs::settings(cx).terminal_font_size),
                |size, cx| {
                    let size = size.clamp(TERMINAL_FONT_SIZES.0, TERMINAL_FONT_SIZES.1) as f32;
                    Prefs::update_settings(cx, move |s| s.terminal_font_size = size);
                },
            ),
        ))
        .item(SettingItem::new(
            t!("settings.ligatures").into_owned(),
            SettingField::switch(
                |cx| Prefs::settings(cx).ligatures,
                |on, cx| Prefs::update_settings(cx, move |s| s.ligatures = on),
            ),
        ))
}

/// An empty field goes back to the theme's accent; anything but `#rrggbb` is refused.
fn set_accent(value: &str, cx: &mut gpui::App) {
    let value = value.trim();
    if value.is_empty() {
        Prefs::update_settings(cx, |s| s.accent = None);
    } else if parse_accent(value).is_some() {
        let accent = value.to_lowercase();
        Prefs::update_settings(cx, move |s| s.accent = Some(accent.clone()));
    } else {
        show_error(t!("settings.accent_invalid").into_owned(), cx);
    }
}
