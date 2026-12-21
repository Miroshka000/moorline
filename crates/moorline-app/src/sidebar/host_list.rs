//! The hosts part of the column: "Hosts" with "+", search with the tag filter, the group tree
//! and what the column shows without hosts.

use super::{HostFilter, HostSidebar, SidebarEvent, all_tags, host_sections, tag_menu};
use gpui::{
    AnyElement, App, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement,
    Styled, WeakEntity, Window, div,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::Input;
use gpui_component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_component::{ActiveTheme as _, IconName, Sizable as _, h_flex, v_flex};
use rust_i18n::t;

impl HostSidebar {
    pub(super) fn filter(&self, cx: &App) -> HostFilter {
        HostFilter {
            query: self.search.read(cx).value().to_string(),
            tag: self.tag.clone(),
        }
    }

    /// "Hosts" with "+" (new host, import); folded, only the "+".
    pub(super) fn render_hosts_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let sidebar = cx.weak_entity();
        let add = Button::new("sidebar-add-host")
            .debug_selector(|| "sidebar-add-host".to_owned())
            .icon(IconName::Plus)
            .ghost()
            .xsmall()
            .tooltip(t!("sidebar.add").into_owned())
            .dropdown_menu(move |menu, _, _| add_menu(menu, &sidebar));
        if self.collapsed {
            return h_flex().justify_center().py_1().child(add);
        }
        h_flex()
            .px_3()
            .pt_2()
            .pb_1()
            .gap_1()
            .child(
                div()
                    .flex_1()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().muted_foreground)
                    .child(t!("sidebar.hosts").into_owned()),
            )
            .child(add)
    }

    /// Search and the tag filter (open column only).
    pub(super) fn render_search(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if self.collapsed {
            return None;
        }
        Some(
            h_flex()
                .gap_1()
                .px_2()
                .pb_1()
                .child(
                    div()
                        .flex_1()
                        .child(Input::new(&self.search).small().cleanable(true)),
                )
                .child(self.render_tag_menu(cx)),
        )
    }

    fn render_tag_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let tags = all_tags(self.directory.read(cx).hosts());
        let current = self.tag.clone();
        let sidebar = cx.weak_entity();
        let label = current
            .clone()
            .unwrap_or_else(|| t!("sidebar.all_tags").into_owned());
        Button::new("sidebar-tags")
            .label(label)
            .ghost()
            .small()
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| tag_menu(menu, &tags, current.as_deref(), &sidebar))
    }

    pub(super) fn render_host_tree(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let filter = self.filter(cx);
        let directory = self.directory.read(cx);
        let sections = host_sections(directory.hosts(), directory.groups(), &filter);
        if sections.is_empty() {
            return self.render_no_hosts(directory.hosts().is_empty(), cx);
        }
        let filtering = !filter.is_empty();
        sections
            .into_iter()
            .filter_map(|section| self.render_section(section, filtering, cx))
            .collect()
    }

    /// No hosts at all: one button for the first; nothing found: one sentence.
    fn render_no_hosts(&self, none_saved: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.collapsed {
            return Vec::new();
        }
        let muted = cx.theme().muted_foreground;
        if !none_saved {
            let text = div()
                .px_3()
                .py_2()
                .text_sm()
                .text_color(muted)
                .child(t!("sidebar.nothing_found").into_owned());
            return vec![text.into_any_element()];
        }
        let first = Button::new("sidebar-first-host")
            .debug_selector(|| "sidebar-first-host".to_owned())
            .label(t!("sidebar.new_host").into_owned())
            .small()
            .on_click(cx.listener(|_, _, _, cx| cx.emit(SidebarEvent::NewHost)));
        let empty = v_flex()
            .px_3()
            .py_2()
            .gap_2()
            .items_start()
            .text_sm()
            .text_color(muted)
            .child(t!("sidebar.no_hosts").into_owned())
            .child(first);
        vec![empty.into_any_element()]
    }
}

/// The "+" menu: a new host, or the import of `~/.ssh/config`.
fn add_menu(menu: PopupMenu, sidebar: &WeakEntity<HostSidebar>) -> PopupMenu {
    let emit = |event: SidebarEvent| {
        let sidebar = sidebar.clone();
        move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
            let _gone = sidebar.update(cx, |_, cx| cx.emit(event.clone()));
        }
    };
    menu.item(
        PopupMenuItem::new(t!("sidebar.new_host").into_owned())
            .on_click(emit(SidebarEvent::NewHost)),
    )
    .item(
        PopupMenuItem::new(t!("sidebar.import").into_owned())
            .on_click(emit(SidebarEvent::ImportConfig)),
    )
}
