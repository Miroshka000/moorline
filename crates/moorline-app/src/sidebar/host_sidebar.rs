use super::{ColumnPage, HostFilter, all_tags, host_sections, tag_menu};
use crate::hosts::{DirectoryChanged, HostDirectory};
use crate::sections::Section;
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, FontWeight,
    InteractiveElement, IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled,
    Subscription, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::{ActiveTheme as _, IconName, Sizable as _, h_flex, v_flex};
use moorline_api::agent::AgentMode;
use moorline_api::ids::{GroupId, HostId};
use rust_i18n::t;
use std::collections::BTreeSet;

/// Width of the column, open and folded to icons.
const OPEN_WIDTH: f32 = 248.;
const COLLAPSED_WIDTH: f32 = 52.;

/// What the user asked for in the left column.
#[derive(Debug, Clone, PartialEq)]
pub enum SidebarEvent {
    /// Open a terminal to the host.
    Connect(HostId),
    /// Change the host's agent mode ("no questions" asks first).
    SetMode(HostId, AgentMode),
    /// Open (or switch to) a page of the column.
    OpenSection(Section),
    /// A new host in the host editor.
    NewHost,
    /// The host editor of a saved host.
    EditHost(HostId),
    /// The `~/.ssh/config` import.
    ImportConfig,
    /// The SFTP page with this host on the right.
    OpenSftp(HostId),
}

/// The left column, as in Termius: the pages on top (SFTP, keys, forwards, snippets, known
/// hosts, journal), the hosts below them (a "+" for a new host or an import, search with a tag
/// filter, groups that fold), Settings at the bottom. Folded, it shows the pages as icons and
/// the hosts as colored initials.
pub struct HostSidebar {
    pub(super) directory: Entity<HostDirectory>,
    search: Entity<InputState>,
    pub(super) tag: Option<String>,
    pub(super) collapsed: bool,
    /// Groups folded by the user; folding one hides its subgroups too.
    pub(super) folded: BTreeSet<Option<GroupId>>,
    /// The page of the active tab, highlighted.
    pub(super) active: Option<ColumnPage>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<SidebarEvent> for HostSidebar {}

impl HostSidebar {
    /// The column over `directory`, open.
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
            active: None,
            _subscriptions: subscriptions,
        }
    }

    /// Ctrl+Shift+E (Cmd+Shift+E): open, or folded to icons and colored initials.
    pub fn toggle_collapsed(&mut self, cx: &mut Context<Self>) {
        self.collapsed = !self.collapsed;
        cx.notify();
    }

    /// Whether the column is folded to icons.
    pub fn is_collapsed(&self) -> bool {
        self.collapsed
    }

    /// The page the column highlights.
    pub fn active(&self) -> Option<ColumnPage> {
        self.active
    }

    /// Highlights the page of the active tab (`None`: a terminal or an editor).
    pub fn set_active(&mut self, page: Option<ColumnPage>, cx: &mut Context<Self>) {
        self.active = page;
        cx.notify();
    }

    fn filter(&self, cx: &App) -> HostFilter {
        HostFilter {
            query: self.search.read(cx).value().to_string(),
            tag: self.tag.clone(),
        }
    }

    /// "Hosts" with "+" (new host, import); folded, only the "+".
    fn render_hosts_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let sidebar = cx.weak_entity();
        let add = Button::new("sidebar-add-host")
            .debug_selector(|| "sidebar-add-host".to_owned())
            .icon(IconName::Plus)
            .ghost()
            .xsmall()
            .tooltip(t!("sidebar.add").into_owned())
            .dropdown_menu(move |menu, _, _| {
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
            });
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
    fn render_search(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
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

    fn render_host_tree(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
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

    /// Settings and the fold button.
    fn render_footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let fold = Button::new("sidebar-collapse")
            .debug_selector(|| "sidebar-collapse".to_owned())
            .icon(if self.collapsed {
                IconName::PanelLeftOpen
            } else {
                IconName::PanelLeftClose
            })
            .ghost()
            .small()
            .tooltip(t!("sidebar.toggle").into_owned())
            .on_click(cx.listener(|this, _, _, cx| this.toggle_collapsed(cx)));
        let footer = v_flex()
            .py_1()
            .border_t_1()
            .border_color(cx.theme().sidebar_border);
        if self.collapsed {
            return footer
                .gap_1()
                .child(self.render_settings_row(cx))
                .child(h_flex().justify_center().child(fold));
        }
        footer.child(
            h_flex()
                .pr_1()
                .child(div().flex_1().min_w_0().child(self.render_settings_row(cx)))
                .child(fold),
        )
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
        let (background, foreground, border) = (
            theme.sidebar,
            theme.sidebar_foreground,
            theme.sidebar_border,
        );
        v_flex()
            .id("host-sidebar")
            .w(px(width))
            .flex_none()
            .h_full()
            .bg(background)
            .text_color(foreground)
            .border_r_1()
            .border_color(border)
            .child(self.render_sections(cx))
            .child(div().h(px(1.)).mx_2().bg(border))
            .child(self.render_hosts_header(cx))
            .children(self.render_search(cx))
            .child(
                v_flex()
                    .id("host-sidebar-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .pb_2()
                    .children(self.render_host_tree(cx)),
            )
            .child(self.render_footer(cx))
    }
}
