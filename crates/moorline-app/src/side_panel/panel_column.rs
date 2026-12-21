use super::PanelKind;
use gpui::{
    AnyElement, AnyView, App, InteractiveElement as _, IntoElement, ParentElement, Styled, Window,
    div, px,
};
use gpui_component::button::{Button, ButtonGroup};
use gpui_component::{ActiveTheme as _, Selectable as _, Sizable as _, v_flex};

/// Width of the right column.
pub const PANEL_WIDTH: f32 = 400.;

/// The right column: the switcher on top, then the panel of the focused host, or `empty`
/// (a sentence) when the tab has no host.
pub fn panel_column(
    kind: PanelKind,
    body: Option<AnyView>,
    empty: String,
    on_pick: impl Fn(PanelKind, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let content = match body {
        Some(view) => div().flex_1().min_h_0().child(view).into_any_element(),
        None => v_flex()
            .flex_1()
            .items_center()
            .justify_center()
            .p_4()
            .text_sm()
            .text_color(theme.muted_foreground)
            .child(empty)
            .into_any_element(),
    };
    v_flex()
        .id("context-panel")
        .w(px(PANEL_WIDTH))
        .flex_none()
        .h_full()
        .border_l_1()
        .border_color(theme.border)
        .bg(theme.background)
        .child(div().p_2().flex_none().child(switcher(kind, on_pick)))
        .child(content)
        .into_any_element()
}

/// SFTP, ports, Docker, logs, snippets: the page shown is selected; tests find each as
/// `panel-<key>`.
fn switcher(
    kind: PanelKind,
    on_pick: impl Fn(PanelKind, &mut Window, &mut App) + 'static,
) -> ButtonGroup {
    PanelKind::ALL
        .iter()
        .enumerate()
        .fold(
            ButtonGroup::new("context-panel-switch").small().outline(),
            |group, (index, choice)| {
                let key = choice.key();
                group.child(
                    Button::new(("context-panel-kind", index))
                        .debug_selector(move || format!("panel-{key}"))
                        .label(choice.title())
                        .selected(*choice == kind),
                )
            },
        )
        .on_click(move |selected: &Vec<usize>, window, cx| {
            if let Some(kind) = selected
                .first()
                .and_then(|index| PanelKind::ALL.get(*index))
            {
                on_pick(*kind, window, cx);
            }
        })
}
