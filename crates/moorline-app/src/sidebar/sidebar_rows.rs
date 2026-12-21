//! What the host part of the column lists: group headings that fold, host rows (color, session
//! state, agent mode) with a menu, and the colored initials of the folded column.

use super::{HostSection, HostSidebar, SidebarEvent};
use crate::agent_modes::{mode_label, mode_menu};
use crate::hosts::host_color;
use crate::terminal::Liveness;
use gpui::{
    AnyElement, App, Context, ElementId, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, WeakEntity, Window, div, px,
};
use gpui_component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_component::{ActiveTheme as _, IconName, h_flex, v_flex};
use moorline_api::agent::AgentMode;
use moorline_api::ids::{GroupId, HostId};
use moorline_api::model::Host;
use rust_i18n::t;

/// Indent of the first heading level and of each level below it.
const HEADING_INDENT: (f32, f32) = (8., 12.);

impl HostSidebar {
    /// A group heading and its hosts; `None` when a group around it is folded. While a search
    /// or tag filter is on, or the column is folded to icons, no group is folded.
    pub(super) fn render_section(
        &self,
        section: HostSection,
        filtering: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        // The folded column has no headings to unfold a group with: it lists every host.
        let folded =
            |group: Option<GroupId>| !filtering && !self.collapsed && self.folded.contains(&group);
        if section.ancestors.iter().any(|g| folded(Some(*g))) {
            return None;
        }
        let open = !folded(section.group);
        let heading = if self.collapsed {
            None
        } else {
            Some(self.render_heading(&section, open, cx))
        };
        let rows: Vec<AnyElement> = if open {
            section
                .hosts
                .iter()
                .map(|host| self.render_host(host, cx))
                .collect()
        } else {
            Vec::new()
        };
        Some(v_flex().children(heading).children(rows).into_any_element())
    }

    fn render_heading(
        &self,
        section: &HostSection,
        open: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let group = section.group;
        let title = if section.title.is_empty() {
            t!("sidebar.ungrouped").into_owned()
        } else {
            section.title.clone()
        };
        let indent = HEADING_INDENT.0 + HEADING_INDENT.1 * section.depth as f32;
        let selector = format!("sidebar-group-{title}");
        h_flex()
            .id(group_element_id(group))
            .debug_selector(move || selector)
            .gap_1()
            .pl(px(indent))
            .pr_2()
            .py_1()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .cursor_pointer()
            .child(if open {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            })
            .child(title)
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.folded.remove(&group) {
                    this.folded.insert(group);
                }
                cx.notify();
            }))
            .into_any_element()
    }

    /// A host: a click connects, the right button opens its menu. Tests find it as
    /// `sidebar-host-<label>`.
    fn render_host(&self, host: &Host, cx: &mut Context<Self>) -> AnyElement {
        let id = host.id;
        let mode = host.agent_mode;
        let label = host.label.clone();
        let sidebar = cx.weak_entity();
        let liveness = self.directory.read(cx).liveness(id);
        let theme = cx.theme();
        let row = h_flex()
            .id(host_element_id(id))
            .debug_selector(move || format!("sidebar-host-{label}"))
            .gap_2()
            .px_2()
            .py_1()
            .mx_1()
            .rounded(theme.radius)
            .cursor_pointer()
            .hover(|style| style.bg(theme.list_hover))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(SidebarEvent::Connect(id))));
        let color = host_color(host, cx);
        let row = if self.collapsed {
            row.justify_center()
                .child(initial_badge(&host.label, color, liveness, cx))
        } else {
            row.child(div().size(px(8.)).rounded_sm().bg(color).flex_none())
                .child(host_label(&host.label))
                .children(state_dot(liveness, cx))
                .child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(mode_label(mode)),
                )
        };
        row.context_menu(move |menu, _, _| host_menu(menu, id, mode, &sidebar))
            .into_any_element()
    }
}

/// The session dot of a host with a session; nothing without one.
fn state_dot(liveness: Liveness, cx: &App) -> Option<impl IntoElement> {
    (liveness != Liveness::None).then(|| {
        div()
            .size(px(7.))
            .rounded_full()
            .flex_none()
            .bg(liveness.color(cx))
    })
}

fn host_label(label: &str) -> impl IntoElement {
    div()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_sm()
        .child(label.to_owned())
}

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
fn host_menu(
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

/// The folded column's marker: the label's first letter on the host color, with the session
/// dot in its corner.
fn initial_badge(label: &str, color: gpui::Hsla, liveness: Liveness, cx: &App) -> impl IntoElement {
    let initial: String = label
        .chars()
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default();
    let badge = div()
        .size(px(26.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(cx.theme().radius)
        .bg(color)
        .text_color(gpui::white())
        .text_xs()
        .child(initial);
    div().relative().child(badge).children(
        state_dot(liveness, cx)
            .map(|dot| div().absolute().bottom(px(-2.)).right(px(-2.)).child(dot)),
    )
}

fn host_element_id(id: HostId) -> ElementId {
    ElementId::Name(SharedString::from(format!("host-{id}")))
}

fn group_element_id(group: Option<GroupId>) -> ElementId {
    let name = group.map_or_else(|| "group-none".to_owned(), |id| format!("group-{id}"));
    ElementId::Name(SharedString::from(name))
}
