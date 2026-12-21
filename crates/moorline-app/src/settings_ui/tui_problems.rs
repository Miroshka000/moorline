use super::hint_text;
use gpui::{App, InteractiveElement as _, ParentElement as _, Styled as _, div};
use gpui_component::{ActiveTheme as _, v_flex};
use moorline_ui_panels::look::Section;
use rust_i18n::t;

/// TUI profile files that were skipped when they were read (`<config>/tui-profiles/`), one line
/// per file with what is wrong; `None` when every file was read.
pub fn tui_problems_section(problems: Vec<String>, cx: &App) -> Option<Section> {
    if problems.is_empty() {
        return None;
    }
    let color = cx.theme().danger;
    let lines = problems.into_iter().enumerate().map(|(index, problem)| {
        div()
            .debug_selector(move || format!("tui-profile-problem-{index}"))
            .text_sm()
            .text_color(color)
            .child(problem)
    });
    let hint = hint_text(t!("settings.tui_profiles_skipped").into_owned(), cx);
    Some(
        Section::new(t!("settings.tui_profiles").into_owned())
            .child(v_flex().gap_1().children(lines))
            .child(hint),
    )
}
