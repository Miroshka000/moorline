use super::all_tabs::more_tabs;
use super::tab_widths::{TAB_GAP, TAB_START, TabWidth, hidden_tabs, tab_widths, total};
use super::{TabInfo, Workspace, WorkspaceTab};
use crate::layout::PaneId;
use crate::palette::PaletteScope;
use crate::shell::STRIP_HEIGHT;
use gpui::{
    App, AppContext as _, Context, Corners, Div, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Pixels, Rems, Render, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};
use gpui_component::tooltip::Tooltip;
use gpui_component::{ActiveTheme as _, IconName, h_flex};
use moorline_ui_panels::look::{
    Berth, HostLine, Plate, SoftButton, SoftWheel, Touch, Unfold, icon_button, inked, unfold,
};

/// What "+" takes: its side and the air around it.
const ADD_WIDTH: Rems = Rems(2.125);
/// The least that stays empty, to take the window by.
const GRIP: Pixels = px(40.);
/// Air over a tab, and its shoulders.
pub(super) const TAB_AIR: Pixels = px(5.);
const TAB_SHOULDER: Pixels = px(8.);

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
            .bg(theme.popover)
            .border_1()
            .border_color(theme.drag_border)
            .text_sm()
            .text_color(theme.foreground)
            .child(self.title.clone())
    }
}

/// The tabs, "3 more" and "+". A tab has the line of its host with the session's state and the
/// title; a click selects, a middle click closes, a drag reorders. The open tab is a piece of the
/// page below it, and that piece glides to the next one. When tabs do not fit, however narrow, the
/// wheel turns the strip and "more" lists all of them. The open one is always in sight.
pub(super) fn render_tabs(
    workspace: &Workspace,
    window: &Window,
    cx: &mut Context<Workspace>,
) -> impl IntoElement + use<> {
    let row = &workspace.row;
    let directory = workspace.directory.read(cx);
    let tabs = workspace.tabs.iter();
    let tabs: Vec<TabInfo> = tabs.map(|tab| TabInfo::of(tab, directory, cx)).collect();
    let open = workspace.tabs.active_index();
    let room = row.area() - ADD_WIDTH.to_pixels(window.rem_size()) - GRIP;
    let widths = tab_widths(&tabs, open, room, window, cx);
    let is_crowded = total(widths.iter().map(|width| width.all)) > room;
    let hidden = is_crowded.then(|| hidden_tabs(&widths, row.seen()).max(1));
    let more = more_tabs(hidden, &tabs, open, cx);
    let strip = strip_of(tabs, &widths, workspace, cx);
    h_flex()
        .relative()
        .flex_1()
        .min_w_0()
        .h_full()
        .child(row.measure())
        .child(strip)
        .child(more)
        .child(add_button(cx))
        .child(div().flex_1().min_w(GRIP))
}

/// "+": the hosts to connect to.
fn add_button(cx: &mut Context<Workspace>) -> SoftButton {
    icon_button(
        "tab-new",
        IconName::Plus,
        rust_i18n::t!("tabs.new").into_owned(),
    )
    .mx_1()
    .occlude()
    .on_click(cx.listener(|this, _, window, cx| {
        this.open_palette(PaletteScope::Hosts, window, cx);
    }))
}

/// The part of the strip that the wheel turns.
fn strip_of(
    tabs: Vec<TabInfo>,
    widths: &[TabWidth],
    workspace: &Workspace,
    cx: &mut Context<Workspace>,
) -> Stateful<Div> {
    let berth = Berth::default();
    let plate = berth
        .glider("open", cx.theme().tab_active)
        .round(shoulders());
    let glide = &workspace.row.glide;
    h_flex()
        .id("tab-strip")
        .relative()
        .h_full()
        .items_end()
        .min_w_0()
        .overflow_x_scroll()
        .track_scroll(glide.scroll())
        .child(plate)
        .children(tabs_in_places(tabs, widths, workspace, &berth, cx))
        .child(SoftWheel::of(glide))
}

/// Every tab in its place, and between them the places of closed tabs that fold up. The open tab
/// tells `berth` where it is.
fn tabs_in_places(
    tabs: Vec<TabInfo>,
    widths: &[TabWidth],
    workspace: &Workspace,
    berth: &Berth,
    cx: &mut Context<Workspace>,
) -> Vec<Unfold> {
    let open = workspace.tabs.active_index();
    let ids = workspace.tabs.iter().map(WorkspaceTab::id);
    let mut tabs: Vec<Unfold> = tabs
        .into_iter()
        .zip(widths)
        .zip(ids)
        .enumerate()
        .map(|(index, ((info, width), id))| {
            let here = (Some(index) == open).then_some(berth);
            let tab = render_tab((id, index), info, *width, here, cx);
            room_of(id.0, tab).from_nothing()
        })
        .collect();
    // The last one first: the places of the others stay right.
    for closed in workspace.motion.closing.iter().rev() {
        let place = closed.index.min(tabs.len());
        let left = closed.render(cx).h(STRIP_HEIGHT - TAB_AIR);
        tabs.insert(place, room_of(closed.id, left).closing());
    }
    tabs
}

/// The place of a tab in the strip: it opens for a new tab and folds up after a closed one.
fn room_of(tab: u64, content: impl IntoElement) -> Unfold {
    unfold(("tab-room", tab), Some(content)).sideways()
}

/// One tab. Its "×" shows while it is open or under the pointer; where a tab has no room for it, it
/// lies on the end of the title.
fn render_tab(
    (id, index): (PaneId, usize),
    info: TabInfo,
    width: TabWidth,
    here: Option<&Berth>,
    cx: &mut Context<Workspace>,
) -> Stateful<Div> {
    let (title, touch) = (SharedString::from(info.title), Touch::default());
    let whole_title = width.is_cut.then(|| title.clone());
    let dragged = DraggedTab {
        index,
        title: title.clone(),
    };
    let open = here.is_some();
    let mark = info.line.map(|(color, state)| {
        touch.follow("mark", open, move |share| {
            let mark = HostLine::mark(color, state).stretched(share);
            div().flex_none().mr(TAB_GAP).child(mark)
        })
    });
    // As the lit plate looks on the strip, but nothing shows through.
    let lit = cx.theme().title_bar.blend(cx.theme().list_hover);
    let under = if open { lit.opacity(0.) } else { lit };
    let close = close_button(index, cx);
    let close = touch.follow("close", open, move |shown| {
        let close = close.opacity(shown);
        let close = h_flex()
            .px_1()
            .py_0p5()
            .bg(under.opacity(shown))
            .child(close);
        h_flex()
            .absolute()
            .right_0()
            .top_0()
            .bottom_0()
            .child(close)
    });
    let title = inked(&touch, "title", open, title, cx);
    tab_frame(id, index, &touch, open, cx)
        .w(width.all)
        .children(here.map(|berth| berth.here(id.0)))
        .children(mark)
        .child(div().flex_1().min_w_0().mr(width.after_title).child(title))
        .child(close)
        .when_some(whole_title, |tab, title| {
            tab.tooltip(move |window, cx| Tooltip::new(title.clone()).build(window, cx))
        })
        .on_drag(dragged, |dragged: &DraggedTab, _, _, cx: &mut App| {
            let title = dragged.title.clone();
            cx.new(|_| DraggedTabPreview { title })
        })
}

/// The tab itself, with what the mouse does to it.
fn tab_frame(
    id: PaneId,
    index: usize,
    touch: &Touch,
    open: bool,
    cx: &mut Context<Workspace>,
) -> Stateful<Div> {
    let lit = cx.theme().list_hover;
    // The open tab is lit by the page already.
    let warm = if open { lit.opacity(0.) } else { lit };
    let plate = Plate::new("plate", warm).round(shoulders()).tells(touch);
    h_flex()
        .id(("tab", id.0 as usize))
        // The strip under it still feels the wheel.
        .block_mouse_except_scroll()
        .relative()
        .h(STRIP_HEIGHT - TAB_AIR)
        .flex_none()
        .overflow_hidden()
        .pl(TAB_START)
        .cursor_pointer()
        .child(plate)
        // Pressing a tab is not the start of moving the window.
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .on_click(cx.listener(move |this, _, window, cx| this.pick_tab(index, window, cx)))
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

/// Round where a tab meets the strip, straight where it meets the page.
fn shoulders() -> Corners<Pixels> {
    Corners {
        top_left: TAB_SHOULDER,
        top_right: TAB_SHOULDER,
        ..Corners::default()
    }
}

/// "×", on the open tab and on the one under the pointer.
fn close_button(index: usize, cx: &mut Context<Workspace>) -> SoftButton {
    icon_button(
        ("tab-close", index),
        IconName::Close,
        rust_i18n::t!("tabs.close").into_owned(),
    )
    .small()
    .tab_stop(false)
    .debug_selector(move || format!("tab-close-{index}"))
    // The tab never hears of the press: a hand that moves a little would drag it instead.
    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
    .on_click(cx.listener(move |this, _, window, cx| {
        cx.stop_propagation();
        this.close_tab(index, window, cx);
    }))
}
