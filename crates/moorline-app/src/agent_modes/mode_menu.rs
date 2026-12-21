use super::{MODES, mode_label};
use gpui::{App, Window};
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use moorline_api::agent::AgentMode;
use std::rc::Rc;

/// The modes as menu items, the `current` one checked; picking one calls `pick`. The tab, the
/// status line and the host's menu all list them this way.
pub fn mode_menu(
    menu: PopupMenu,
    current: AgentMode,
    pick: impl Fn(AgentMode, &mut Window, &mut App) + 'static,
) -> PopupMenu {
    let pick = Rc::new(pick);
    MODES.iter().fold(menu, |menu, mode| {
        let pick = Rc::clone(&pick);
        let mode = *mode;
        menu.item(
            PopupMenuItem::new(mode_label(mode))
                .checked(mode == current)
                .on_click(move |_, window, cx| pick(mode, window, cx)),
        )
    })
}
