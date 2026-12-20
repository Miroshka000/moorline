use super::{TabInfo, Workspace, agent_mode_button};
use crate::agent_modes::mode_label;
use gpui::{
    AnyElement, App, AppContext as _, Context, Div, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Render, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div,
    px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{ActiveTheme as _, IconName, Sizable as _, h_flex};

/// Height of the tab strip.
const STRIP_HEIGHT: f32 = 34.;
/// Widest a tab grows; longer titles are cut.
const TAB_MAX_WIDTH: f32 = 240.;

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

/// One tab: host color, session state, title, the host's agent mode and a close button.
fn render_tab(
    index: usize,
    info: TabInfo,
    active: bool,
    cx: &mut Context<Workspace>,
) -> AnyElement {
    let title = SharedString::from(info.title.clone());
    let dragged = DraggedTab {
        index,
        title: title.clone(),
    };
    let mode = info.mode.zip(info.host).map(|(mode, host)| {
        agent_mode_button(("tab-mode", index), mode_label(mode), host, mode, cx)
    });
    let close = Button::new(("tab-close", index))
        .icon(IconName::Close)
        .ghost()
        .xsmall()
        .on_click(cx.listener(move |this, _, window, cx| this.close_tab(index, window, cx)));
    tab_frame(index, active, cx)
        .child(tab_markers(&info, cx))
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .child(title),
        )
        .children(mode)
        .child(close)
        .on_drag(dragged, |dragged: &DraggedTab, _, _, cx: &mut App| {
            let title = dragged.title.clone();
            cx.new(|_| DraggedTabPreview { title })
        })
        .into_any_element()
}

/// The tab itself: colors of the active state; click selects, middle-click closes, a dropped
/// tab moves here.
fn tab_frame(index: usize, active: bool, cx: &mut Context<Workspace>) -> Stateful<Div> {
    let theme = cx.theme();
    let (background, foreground) = if active {
        (theme.tab_active, theme.tab_active_foreground)
    } else {
        (theme.tab, theme.tab_foreground)
    };
    h_flex()
        .id(("tab", index))
        .h_full()
        .gap_2()
        .pl_3()
        .pr_1()
        .max_w(px(TAB_MAX_WIDTH))
        .border_r_1()
        .border_color(theme.border)
        .text_sm()
        .cursor_pointer()
        .bg(background)
        .text_color(foreground)
        .on_click(cx.listener(move |this, _, window, cx| {
            this.tabs.select(index);
            this.focus_active(window, cx);
        }))
        .on_mouse_up(
            MouseButton::Middle,
            cx.listener(move |this, _, window, cx| this.close_tab(index, window, cx)),
        )
        .drag_over::<DraggedTab>(|style, _, _, cx| style.bg(cx.theme().drop_target))
        .on_drop(cx.listener(move |this, dragged: &DraggedTab, window, cx| {
            if this.tabs.move_tab(dragged.index, index) {
                this.focus_active(window, cx);
            }
        }))
}

/// The host's color stripe and the session's state dot.
fn tab_markers(info: &TabInfo, cx: &App) -> impl IntoElement {
    let stripe = info.color.unwrap_or(cx.theme().transparent);
    h_flex()
        .gap_2()
        .flex_none()
        .child(div().w(px(3.)).h(px(16.)).rounded_sm().bg(stripe))
        .child(
            div()
                .size(px(7.))
                .rounded_full()
                .bg(info.liveness_color(cx)),
        )
}
