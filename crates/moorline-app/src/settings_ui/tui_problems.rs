use gpui::{InteractiveElement as _, ParentElement as _, Styled as _, div};
use gpui_component::setting::{SettingGroup, SettingItem};
use gpui_component::{ActiveTheme as _, v_flex};
use rust_i18n::t;

/// TUI profile files that were skipped when they were read (`<config>/tui-profiles/`), one line
/// per file with what is wrong; `None` when every file was read.
pub fn tui_problems_group(problems: Vec<String>) -> Option<SettingGroup> {
    if problems.is_empty() {
        return None;
    }
    let item = SettingItem::render(move |_, _, cx| {
        let color = cx.theme().danger;
        v_flex()
            .gap_1()
            .children(problems.iter().enumerate().map(|(index, problem)| {
                div()
                    .debug_selector(move || format!("tui-profile-problem-{index}"))
                    .text_sm()
                    .text_color(color)
                    .child(problem.clone())
            }))
    });
    Some(
        SettingGroup::new()
            .title(t!("settings.tui_profiles").into_owned())
            .description(t!("settings.tui_profiles_skipped").into_owned())
            .item(item),
    )
}
