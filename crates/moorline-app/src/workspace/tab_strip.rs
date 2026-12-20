use super::{TabInfo, Workspace};
use crate::agent_modes::{MODES, mode_label};
use gpui::{
    AnyElement, App, AppContext as _, Context, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder as _, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::{ActiveTheme as _, IconName, Sizable as _, h_flex};

/// Height of the tab strip.
const STRIP_HEIGHT: f32 = 34.;

/// A tab being dragged to a new place.
#[derive(Debug, Clone)]
pub struct DraggedTab {
    pub index: usize,
    pub title: SharedString,
}

/// What follows the pointer while a tab is dragged.
pub struct DraggedTabPreview {
    title: SharedString,
}

impl Render for DraggedTabPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .px_3()
            .py_1()
            .rounded(theme.radius)
            .bg(theme.tab_active)
            .border_1()
            .border_color(theme.drag_border)
            .text_sm()
            .child(self.title.clone())
    }
}

/// The tab strip: host color, session state, title and agent mode on every tab; click selects,
/// middle-click closes, drag reorders.
pub fn render_tab_strip(workspace: &Workspace, cx: &mut Context<Workspace>) -> impl IntoElement {
    let directory = workspace.directory.read(cx);
    let infos: Vec<TabInfo> = workspace
        .tabs
        .iter()
        .map(|tab| TabInfo::of(tab, directory, cx))
        .collect();
    let active = workspace.tabs.active_index();
    let tabs: Vec<AnyElement> = infos
        .into_iter()
        .enumerate()
        .map(|(index, info)| render_tab(index, info, Some(index) == active, cx))
        .collect();
    let theme = cx.theme();
    h_flex()
        .id("tab-strip")
        .h(px(STRIP_HEIGHT))
        .flex_none()
        .w_full()
        .overflow_x_scroll()
        .bg(theme.tab_bar)
        .border_b_1()
        .border_color(theme.border)
        .children(tabs)
        .child(
            Button::new("tab-new")
                .icon(IconName::Plus)
                .ghost()
                .xsmall()
                .ml_1()
                .tooltip(rust_i18n::t!("tabs.new").into_owned())
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_palette(crate::palette::PaletteScope::Hosts, window, cx);
                })),
        )
}

fn render_tab(
    index: usize,
    info: TabInfo,
    active: bool,
    cx: &mut Context<Workspace>,
) -> AnyElement {
    let theme = cx.theme();
    let liveness = info.liveness_color(cx);
    let stripe = info.color.unwrap_or(theme.transparent);
    let title = SharedString::from(info.title.clone());
    let dragged = DraggedTab {
        index,
        title: title.clone(),
    };
    let mode = info
        .mode
        .zip(info.host)
        .map(|(mode, host)| mode_button(index, host, mode, cx));
    h_flex()
        .id(("tab", index))
        .h_full()
        .gap_2()
        .pl_3()
        .pr_1()
        .max_w(px(240.))
        .border_r_1()
        .border_color(theme.border)
        .text_sm()
        .cursor_pointer()
        .when(active, |tab| {
            tab.bg(theme.tab_active)
                .text_color(theme.tab_active_foreground)
        })
        .when(!active, |tab| {
            tab.bg(theme.tab).text_color(theme.tab_foreground)
        })
        .child(
            div()
                .w(px(3.))
                .h(px(16.))
                .flex_none()
                .rounded_sm()
                .bg(stripe),
        )
        .child(div().size(px(7.)).flex_none().rounded_full().bg(liveness))
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .child(title),
        )
        .children(mode)
        .child(
            Button::new(("tab-close", index))
                .icon(IconName::Close)
                .ghost()
                .xsmall()
                .on_click(
                    cx.listener(move |this, _, window, cx| this.close_tab(index, window, cx)),
                ),
        )
        .on_click(cx.listener(move |this, _, window, cx| {
            this.tabs.select(index);
            this.focus_active(window, cx);
        }))
        .on_mouse_up(
            MouseButton::Middle,
            cx.listener(move |this, _, window, cx| this.close_tab(index, window, cx)),
        )
        .on_drag(dragged, |dragged: &DraggedTab, _, _, cx: &mut App| {
            let title = dragged.title.clone();
            cx.new(|_| DraggedTabPreview { title })
        })
        .drag_over::<DraggedTab>(|style, _, _, cx| style.bg(cx.theme().drop_target))
        .on_drop(cx.listener(move |this, dragged: &DraggedTab, window, cx| {
            if this.tabs.move_tab(dragged.index, index) {
                this.focus_active(window, cx);
            }
        }))
        .into_any_element()
}

/// The host's agent mode on its tab; a click opens the modes.
fn mode_button(
    index: usize,
    host: moorline_api::ids::HostId,
    current: moorline_api::agent::AgentMode,
    cx: &Context<Workspace>,
) -> impl IntoElement {
    let workspace = cx.weak_entity();
    Button::new(("tab-mode", index))
        .label(mode_label(current))
        .ghost()
        .xsmall()
        .dropdown_menu(move |menu, _, _| {
            MODES.iter().fold(menu, |menu, mode| {
                let workspace = workspace.clone();
                let mode = *mode;
                menu.item(
                    PopupMenuItem::new(mode_label(mode))
                        .checked(mode == current)
                        .on_click(move |_, window, cx| {
                            let _gone = workspace.update(cx, |this, cx| {
                                this.set_mode(host, mode, window, cx);
                            });
                        }),
                )
            })
        })
}
