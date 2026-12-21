//! The menus of the host part: the tag filter and a host's own menu.

use super::{HostSidebar, SidebarEvent};
use crate::agent_modes::mode_menu;
use gpui::{App, WeakEntity, Window};
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use moorline_api::agent::AgentMode;
use moorline_api::ids::HostId;
use rust_i18n::t;

/// "All tags" and every tag in use; the current one is checked.
pub fn tag_menu(
    menu: PopupMenu,
    tags: &[String],
    current: Option<&str>,
    sidebar: &WeakEntity<HostSidebar>,
) -> PopupMenu {
    let pick = |tag: Option<String>| {
        let sidebar = sidebar.clone();
        move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
            let _gone = sidebar.update(cx, |this, cx| {
                this.tag = tag.clone();
                cx.notify();
            });
        }
    };
    let all = PopupMenuItem::new(t!("sidebar.all_tags").into_owned())
        .checked(current.is_none())
        .on_click(pick(None));
    tags.iter().fold(menu.item(all).separator(), |menu, tag| {
        menu.item(
            PopupMenuItem::new(tag.clone())
                .checked(current == Some(tag.as_str()))
                .on_click(pick(Some(tag.clone()))),
        )
    })
}

/// A host's menu: connect, SFTP, edit, then its agent mode.
pub(super) fn host_menu(
    menu: PopupMenu,
    host: HostId,
    current: AgentMode,
    sidebar: &WeakEntity<HostSidebar>,
) -> PopupMenu {
    let emit = |event: SidebarEvent| {
        let sidebar = sidebar.clone();
        move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
            let _gone = sidebar.update(cx, |_, cx| cx.emit(event.clone()));
        }
    };
    let menu = menu
        .item(
            PopupMenuItem::new(t!("sidebar.connect").into_owned())
                .on_click(emit(SidebarEvent::Connect(host))),
        )
        .item(
            PopupMenuItem::new(t!("sidebar.sftp").into_owned())
                .on_click(emit(SidebarEvent::OpenSftp(host))),
        )
        .item(
            PopupMenuItem::new(t!("sidebar.edit").into_owned())
                .on_click(emit(SidebarEvent::EditHost(host))),
        )
        .separator()
        .label(t!("agent_mode.title").into_owned());
    let sidebar = sidebar.clone();
    mode_menu(menu, current, move |mode, _, cx| {
        let _gone = sidebar.update(cx, |_, cx| cx.emit(SidebarEvent::SetMode(host, mode)));
    })
}
