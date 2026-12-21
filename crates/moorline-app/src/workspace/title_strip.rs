use super::Workspace;
use super::connect_plate::connect_plate;
use super::tab_strip::render_tabs;
use crate::shell::window_strip;
use gpui::{Context, IntoElement, ParentElement as _, Styled as _, Window};
use gpui_component::{ActiveTheme as _, h_flex};

/// The top of the workspace in one strip: the connect plate, the tabs and the window's buttons.
pub(super) fn render_title_strip(
    workspace: &Workspace,
    window: &Window,
    cx: &mut Context<Workspace>,
) -> impl IntoElement + use<> {
    let content = h_flex()
        .size_full()
        .child(connect_plate(workspace, cx))
        .child(render_tabs(workspace, window, cx));
    window_strip(content.into_any_element(), cx.theme().title_bar, window, cx)
}
