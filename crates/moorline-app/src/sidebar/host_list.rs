//! The hosts part of the column: search with the tag filter and "+" in one line, the group tree
//! and what the column shows without hosts.

use super::{
    HostFilter, HostSidebar, SidebarEvent, all_tags, host_sections, short_names, tag_menu,
};
use gpui::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement, ParentElement, Styled,
    WeakEntity, Window, div, px,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::input::Input;
use gpui_component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_component::{ActiveTheme as _, Sizable as _, h_flex};
use gpui_kit_assets::IconName;
use moorline_api::ids::HostId;
use moorline_ui_panels::look::{icon_button, text_button};
use rust_i18n::t;
use std::collections::BTreeMap;

/// Height of the search line.
const SEARCH_HEIGHT: f32 = 38.;

impl HostSidebar {
    pub(super) fn filter(&self, cx: &App) -> HostFilter {
        HostFilter {
            query: self.search.read(cx).value().to_string(),
            tag: self.tag.clone(),
        }
    }

    /// Search, the tag filter and "+"; folded, only the "+".
    pub(super) fn render_search(&self, cx: &mut Context<Self>) -> AnyElement {
        let sidebar = cx.weak_entity();
        let add = icon_button(
            "sidebar-add-host",
            IconName::Plus,
            t!("sidebar.add").into_owned(),
        )
        .debug_selector(|| "sidebar-add-host".to_owned())
        .dropdown_menu(move |menu, _, _| add_menu(menu, &sidebar));
        let line = h_flex()
            .flex_none()
            .h(px(SEARCH_HEIGHT))
            .border_b_1()
            .border_color(cx.theme().sidebar_border);
        if self.is_collapsed() {
            return line.justify_center().child(add).into_any_element();
        }
        line.pl_1()
            .pr_2()
            .gap_px()
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.search)
                        .small()
                        .appearance(false)
                        .cleanable(true),
                ),
            )
            .children(self.render_tag_filter(cx))
            .child(add)
            .into_any_element()
    }

    /// The tag filter, once any host has a tag. The chosen tag is written on it.
    fn render_tag_filter(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let tags = all_tags(self.directory.read(cx).hosts());
        if tags.is_empty() && self.tag.is_none() {
            return None;
        }
        let current = self.tag.clone();
        let sidebar = cx.weak_entity();
        let tip = t!("sidebar.tags").into_owned();
        let filter = match &current {
            Some(tag) => text_button("sidebar-tags", tag.clone())
                .ghost()
                .text_color(cx.theme().link)
                .tooltip(tip),
            None => icon_button("sidebar-tags", IconName::Tag, tip),
        };
        Some(
            filter.dropdown_menu(move |menu, _, _| {
                tag_menu(menu, &tags, current.as_deref(), &sidebar)
            }),
        )
    }

    pub(super) fn render_host_tree(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let filter = self.filter(cx);
        let directory = self.directory.read(cx);
        let sections = host_sections(directory.hosts(), directory.groups(), &filter);
        if sections.is_empty() {
            return self.render_no_hosts(directory.hosts().is_empty(), cx);
        }
        let listed = || sections.iter().flat_map(|section| &section.hosts);
        let names = short_names(listed().map(|host| host.label.as_str()));
        let names: BTreeMap<HostId, String> = listed().map(|host| host.id).zip(names).collect();
        let filtering = !filter.is_empty();
        sections
            .iter()
            .map(|section| self.render_section(section, &names, filtering, cx))
            .collect()
    }

    /// One sentence; the way to a first host is the "+" right above and the welcome in the middle.
    fn render_no_hosts(&self, none_saved: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.is_collapsed() {
            return Vec::new();
        }
        let text = if none_saved {
            t!("sidebar.no_hosts")
        } else {
            t!("sidebar.nothing_found")
        };
        let note = div()
            .p_3()
            .text_color(cx.theme().muted_foreground)
            .child(text.into_owned());
        vec![note.into_any_element()]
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
