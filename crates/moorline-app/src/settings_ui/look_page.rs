use super::{
    FontField, FontKind, NumberField, density_choices, language_choices, setting, switch_setting,
    terminal_sample, theme_choices, tui_problems_section,
};
use crate::brand::BrandColors;
use crate::prefs::Prefs;
use gpui::{App, AppContext as _, Context, Entity, ParentElement as _, Window};
use moorline_ui_panels::look::{NoColor, Section, color_row, segments};
use rust_i18n::t;

/// Terminal font sizes the field accepts.
const FONT_SIZES: std::ops::RangeInclusive<u32> = 8..=32;

/// The fields of the look page that hold a state of their own.
pub struct LookFields {
    ui_font: Entity<FontField>,
    terminal_font: Entity<FontField>,
    font_size: Entity<NumberField>,
}

impl LookFields {
    /// The font lists and the size.
    pub fn new<V: 'static>(window: &mut Window, cx: &mut Context<V>) -> Self {
        Self {
            ui_font: cx.new(|cx| {
                let pick = |font: Option<String>, cx: &mut App| {
                    Prefs::update_settings(cx, move |s| s.ui_font = font.clone());
                };
                FontField::new(FontKind::Interface, pick, window, cx)
            }),
            terminal_font: cx.new(|cx| {
                let pick = |font: Option<String>, cx: &mut App| {
                    if let Some(font) = font {
                        Prefs::update_settings(cx, move |s| s.terminal_font = font.clone());
                    }
                };
                FontField::new(FontKind::Terminal, pick, window, cx)
            }),
            font_size: cx.new(|cx| {
                let change = |size: u32, cx: &mut App| {
                    Prefs::update_settings(cx, move |s| s.terminal_font_size = size as f32);
                };
                NumberField::new(FONT_SIZES, 1, change, window, cx)
            }),
        }
    }

    /// Shows the stored values.
    pub fn sync(&self, window: &mut Window, cx: &mut App) {
        let settings = Prefs::settings(cx).clone();
        let ui_font = settings.ui_font.unwrap_or_default();
        let size = settings.terminal_font_size.round() as u32;
        self.ui_font
            .update(cx, |field, cx| field.show(&ui_font, window, cx));
        self.terminal_font.update(cx, |field, cx| {
            field.show(&settings.terminal_font, window, cx)
        });
        self.font_size
            .update(cx, |field, cx| field.show(size, window, cx));
    }

    /// Theme and accent, density and language, fonts (`settings.toml`), and the TUI profile files
    /// that were skipped (`tui_problems`, from `TuiProfiles::problems`).
    pub fn sections(&self, tui_problems: Vec<String>, cx: &App) -> Vec<Section> {
        [colors(cx), self.interface(cx), self.terminal(cx)]
            .into_iter()
            .chain(tui_problems_section(tui_problems, cx))
            .collect()
    }

    fn interface(&self, cx: &App) -> Section {
        let settings = Prefs::settings(cx);
        let density = segments(
            "density",
            density_choices(),
            settings.density,
            |density, _, cx| Prefs::update_settings(cx, move |s| s.density = density),
        );
        let languages = language_choices();
        let current = settings.language.as_deref();
        let taken = (languages.iter())
            .map(|(code, _)| *code)
            .find(|code| *code == current)
            .flatten();
        let language = segments("language", languages, taken, |language, _, cx| {
            Prefs::update_settings(cx, move |s| s.language = language.map(str::to_owned));
        });
        let font = self.ui_font.clone();
        Section::new(t!("settings.interface").into_owned())
            .child(setting(t!("settings.language").into(), language, None, cx))
            .child(setting(t!("settings.density").into(), density, None, cx))
            .child(setting(t!("settings.ui_font").into(), font, None, cx))
    }

    fn terminal(&self, cx: &App) -> Section {
        let ligatures = switch_setting(
            "ligatures",
            t!("settings.ligatures").into_owned(),
            Prefs::settings(cx).ligatures,
            None,
            |on, _, cx| Prefs::update_settings(cx, move |s| s.ligatures = on),
            cx,
        );
        let (font, size) = (self.terminal_font.clone(), self.font_size.clone());
        Section::new(t!("settings.terminal").into_owned())
            .child(setting(t!("settings.font").into(), font, None, cx))
            .child(setting(t!("settings.font_size").into(), size, None, cx))
            .child(ligatures)
            .child(terminal_sample(cx))
    }
}

fn colors(cx: &App) -> Section {
    let settings = Prefs::settings(cx);
    let theme = segments("theme", theme_choices(), settings.theme, |theme, _, cx| {
        Prefs::update_settings(cx, move |s| s.theme = theme);
    });
    let own = NoColor {
        name: t!("settings.accent_own").into_owned(),
        color: Some(BrandColors::own_plate()),
    };
    let accent = color_row(
        "accent",
        own,
        settings.accent.as_deref(),
        |hex, _, cx| Prefs::update_settings(cx, move |s| s.accent = hex.clone()),
        cx,
    );
    Section::new(t!("settings.colors").into_owned())
        .child(setting(t!("settings.theme").into(), theme, None, cx))
        .child(setting(t!("settings.accent").into(), accent, None, cx))
}
