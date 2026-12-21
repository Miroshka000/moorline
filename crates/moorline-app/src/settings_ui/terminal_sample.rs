use crate::prefs::Prefs;
use gpui::{
    App, FontFeatures, IntoElement, ParentElement as _, Styled as _, div, font, px, relative,
};
use gpui_component::{ActiveTheme as _, h_flex, v_flex};
use rust_i18n::t;

/// What tells fonts apart: letters that look alike, and pairs that ligatures join.
const LETTERS: &str = "0O 1lI |  != => -> ==";
const LINE_HEIGHT: f32 = 1.3;

/// Two lines as the terminal draws them, to judge the font, its size and its ligatures by.
pub fn terminal_sample(cx: &App) -> impl IntoElement + use<> {
    let settings = Prefs::settings(cx);
    let theme = cx.theme();
    let mut face = font(theme.mono_font_family.clone());
    if !settings.ligatures {
        face.features = FontFeatures::disable_ligatures();
    }
    let prompt = |rest: &'static str| {
        h_flex()
            .child(div().text_color(theme.green).child("deploy@web-1"))
            .child(":")
            .child(div().text_color(theme.blue).child("~"))
            .child(rest)
    };
    let lines = v_flex()
        .w_full()
        .overflow_hidden()
        .p_2p5()
        .border_1()
        .border_color(theme.border)
        .rounded(theme.radius)
        .whitespace_nowrap()
        .font(face)
        .text_size(px(settings.terminal_font_size))
        .line_height(relative(LINE_HEIGHT))
        .child(prompt("$ tail -n 1 app.log"))
        .child(LETTERS);
    let wanted = settings.terminal_font.trim();
    let missing = theme.mono_font_family.as_ref() != wanted;
    v_flex().gap_1().child(lines).children(missing.then(|| {
        let instead = t!(
            "settings.font_missing",
            font = wanted,
            instead = theme.mono_font_family
        );
        super::hint_text(instead.into_owned(), cx)
    }))
}
