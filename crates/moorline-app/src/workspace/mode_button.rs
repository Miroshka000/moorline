use super::{OpenAgentSettings, Workspace};
use crate::agent_modes::mode_menu;
use gpui::{AnyElement, Context, ElementId, IntoElement as _};
use gpui_component::button::ButtonVariants as _;
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use moorline_api::agent::AgentMode;
use moorline_api::ids::HostId;
use moorline_ui_panels::look::text_button;
use rust_i18n::t;

/// A host's agent mode as a small button; a click opens the modes and a way to the agent
/// settings. It stands in the bar over the terminal of the host.
pub fn agent_mode_button(
    id: impl Into<ElementId>,
    label: String,
    host: HostId,
    current: AgentMode,
    cx: &Context<Workspace>,
) -> AnyElement {
    let workspace = cx.weak_entity();
    text_button(id, label)
        .ghost()
        .small()
        .dropdown_menu(move |menu, _, _| {
            let workspace = workspace.clone();
            let modes = mode_menu(menu, current, move |mode, window, cx| {
                let _gone = workspace.update(cx, |this, cx| this.set_mode(host, mode, window, cx));
            });
            modes.separator().item(
                PopupMenuItem::new(t!("agent_mode.settings").into_owned()).on_click(
                    |_, window, cx| window.dispatch_action(Box::new(OpenAgentSettings), cx),
                ),
            )
        })
        .into_any_element()
}
