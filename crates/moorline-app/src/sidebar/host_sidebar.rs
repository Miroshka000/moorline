use super::{HostFilter, HostSection, all_tags, host_sections};
use crate::agent_modes::{MODES, mode_label};
use crate::hosts::{DirectoryChanged, HostDirectory, host_color};
use gpui::{
    AnyElement, App, AppContext as _, Context, ElementId, Entity, EventEmitter, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled,
    Subscription, WeakEntity, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_component::{ActiveTheme as _, IconName, Sizable as _, h_flex, v_flex};
use moorline_api::agent::AgentMode;
use moorline_api::ids::{GroupId, HostId};
use moorline_api::model::Host;
use rust_i18n::t;
use std::collections::BTreeSet;

/// Width of the host column, open and collapsed to icons.
const OPEN_WIDTH: f32 = 248.;
const COLLAPSED_WIDTH: f32 = 48.;

/// What the user asked for in the host column.
#[derive(Debug, Clone, PartialEq)]
pub enum SidebarEvent {
    Connect(HostId),
    SetMode(HostId, AgentMode),
}

/// The host column: search, a tag filter, groups that fold, and a collapsed form that shows only
/// a colored initial per host.
pub struct HostSidebar {
    directory: Entity<HostDirectory>,
    search: Entity<InputState>,
    tag: Option<String>,
    collapsed: bool,
    folded: BTreeSet<Option<GroupId>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<SidebarEvent> for HostSidebar {}

impl HostSidebar {
    pub fn new(
        directory: Entity<HostDirectory>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(t!("sidebar.search").into_owned()));
        let subscriptions = vec![
            cx.subscribe(&directory, |_, _, _: &DirectoryChanged, cx| cx.notify()),
            cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        Self {
            directory,
            search,
            tag: None,
            collapsed: false,
            folded: BTreeSet::new(),
            _subscriptions: subscriptions,
        }
    }

    pub fn is_collapsed(&self) -> bool {
        self.collapsed
    }

    pub fn toggle_collapsed(&mut self, cx: &mut Context<Self>) {
        self.collapsed = !self.collapsed;
        cx.notify();
    }

    /// Focuses the search field (the palette is faster, but the column has its own).
    pub fn focus_search(&self, window: &mut Window, cx: &mut App) {
        self.search
            .update(cx, |search, cx| search.focus(window, cx));
    }

    fn filter(&self, cx: &App) -> HostFilter {
        HostFilter {
            query: self.search.read(cx).value().to_string(),
            tag: self.tag.clone(),
        }
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let collapse = Button::new("sidebar-collapse")
            .icon(if self.collapsed {
                IconName::PanelLeftOpen
            } else {
                IconName::PanelLeftClose
            })
            .ghost()
            .small()
            .tooltip(t!("sidebar.toggle").into_owned())
            .on_click(cx.listener(|this, _, _, cx| this.toggle_collapsed(cx)));
        if self.collapsed {
            return h_flex().justify_center().py_2().child(collapse);
        }
        h_flex()
            .gap_1()
            .p_2()
            .child(
                div()
                    .flex_1()
                    .child(Input::new(&self.search).small().cleanable(true)),
            )
            .child(self.render_tag_menu(cx))
            .child(collapse)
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

    fn render_sections(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let filter = self.filter(cx);
        let directory = self.directory.read(cx);
        let sections = host_sections(directory.hosts(), directory.groups(), &filter);
        if sections.is_empty() {
            let text = if directory.hosts().is_empty() {
                t!("sidebar.no_hosts")
            } else {
                t!("sidebar.nothing_found")
            };
            return vec![
                div()
                    .p_3()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(text.into_owned())
                    .into_any_element(),
            ];
        }
        let filtering = !filter.is_empty();
        sections
            .into_iter()
            .map(|section| self.render_section(section, filtering, cx))
            .collect()
    }

    fn render_section(
        &self,
        section: HostSection,
        filtering: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let folded = !filtering && self.folded.contains(&section.group);
        let group = section.group;
        let title = if section.title.is_empty() {
            t!("sidebar.ungrouped").into_owned()
        } else {
            section.title.clone()
        };
        let heading = (!self.collapsed).then(|| {
            h_flex()
                .id(group_element_id(group))
                .gap_1()
                .pl(px(8. + 12. * section.depth as f32))
                .pr_2()
                .py_1()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .cursor_pointer()
                .child(if folded {
                    IconName::ChevronRight
                } else {
                    IconName::ChevronDown
                })
                .child(title)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.folded.remove(&group) {
                        this.folded.insert(group);
                    }
                    cx.notify();
                }))
        });
        let rows = (!folded).then(|| {
            section
                .hosts
                .iter()
                .map(|host| self.render_host(host, cx))
                .collect::<Vec<_>>()
        });
        v_flex()
            .children(heading)
            .children(rows.into_iter().flatten())
            .into_any_element()
    }

    fn render_host(&self, host: &Host, cx: &mut Context<Self>) -> AnyElement {
        let id = host.id;
        let color = host_color(host, cx);
        let theme = cx.theme();
        let mode = host.agent_mode;
        let sidebar = cx.weak_entity();
        let row = h_flex()
            .id(host_element_id(id))
            .gap_2()
            .px_2()
            .py_1()
            .mx_1()
            .rounded(theme.radius)
            .cursor_pointer()
            .hover(|style| style.bg(theme.list_hover))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(SidebarEvent::Connect(id))));
        let row = if self.collapsed {
            row.justify_center()
                .child(initial_badge(&host.label, color, cx))
        } else {
            row.child(div().size(px(8.)).rounded_full().bg(color).flex_none())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_sm()
                        .child(host.label.clone()),
                )
                .child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(mode_label(mode)),
                )
        };
        row.context_menu(move |menu, _, _| host_menu(menu, id, mode, &sidebar))
            .into_any_element()
    }
}

impl Render for HostSidebar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let width = if self.collapsed {
            COLLAPSED_WIDTH
        } else {
            OPEN_WIDTH
        };
        v_flex()
            .id("host-sidebar")
            .w(px(width))
            .flex_none()
            .h_full()
            .bg(theme.sidebar)
            .text_color(theme.sidebar_foreground)
            .border_r_1()
            .border_color(theme.sidebar_border)
            .child(self.render_header(cx))
            .child(
                v_flex()
                    .id("host-sidebar-list")
                    .flex_1()
                    .overflow_y_scroll()
                    .pb_2()
                    .children(self.render_sections(cx)),
            )
    }
}

fn tag_menu(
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
    let connect = PopupMenuItem::new(t!("sidebar.connect").into_owned())
        .on_click(emit(SidebarEvent::Connect(host)));
    let menu = menu
        .item(connect)
        .separator()
        .label(t!("agent_mode.title").into_owned());
    MODES.iter().fold(menu, |menu, mode| {
        menu.item(
            PopupMenuItem::new(mode_label(*mode))
                .checked(*mode == current)
                .on_click(emit(SidebarEvent::SetMode(host, *mode))),
        )
    })
}

/// The collapsed column's marker: the label's first letter on the host color.
fn initial_badge(label: &str, color: gpui::Hsla, cx: &App) -> impl IntoElement {
    let initial: String = label
        .chars()
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default();
    div()
        .size(px(26.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(cx.theme().radius)
        .bg(color)
        .text_color(gpui::white())
        .text_xs()
        .child(initial)
}

fn host_element_id(id: HostId) -> ElementId {
    ElementId::Name(SharedString::from(format!("host-{id}")))
}

fn group_element_id(group: Option<GroupId>) -> ElementId {
    let name = group.map_or_else(|| "group-none".to_owned(), |id| format!("group-{id}"));
    ElementId::Name(SharedString::from(name))
}
