//! Drawing what is right of the column: the host's bar, the page of the open tab with the host's
//! panel, and what agents wait for. When another tab opens, its page slides in from the side the
//! tab is on while the page before it fades out.

use super::host_bar::render_host_bar;
use super::{PageTurn, Workspace, WorkspaceTab};
use gpui::{
    AnyElement, Context, Div, InteractiveElement as _, IntoElement as _, ParentElement as _,
    Pixels, Styled as _, Window, div, px,
};
use gpui_component::{ActiveTheme as _, h_flex, v_flex};

/// How far a page slides while it arrives, and while it leaves.
const ARRIVES: Pixels = px(28.);
const LEAVES: Pixels = px(12.);

impl Workspace {
    pub(super) fn render_center(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let turn = self.turn_of_pages(window, cx);
        let bar = render_host_bar(self, window, cx);
        let page = self.render_page(window, cx);
        let panel = self.render_context_panel(window, cx);
        let leaving = turn.and_then(|turn| self.render_leaving(&turn, window, cx));
        let now = cx.background_executor().now();
        let arriving = |page: Div| match turn {
            Some(turn) => {
                let left = 1. - turn.share(now);
                page.left(ARRIVES * (turn.side * left)).opacity(1. - left)
            }
            None => page,
        };
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(cx.theme().background)
            .child(self.motion.measure_center())
            .children(leaving)
            .child(
                v_flex()
                    .size_full()
                    .children(bar.map(|bar| arriving(div().relative().flex_none().child(bar))))
                    .child(
                        h_flex()
                            .id("panes")
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .items_stretch()
                            .on_drag_move(cx.listener(Self::drag_panel_edge))
                            .child(arriving(
                                div()
                                    .relative()
                                    .flex_1()
                                    .min_w_0()
                                    .h_full()
                                    .child(self.motion.measure_page())
                                    .child(page),
                            ))
                            .children(panel),
                    )
                    .child(self.feed.clone()),
            )
            .into_any_element()
    }

    /// The panes of the open tab, or the list of hosts while no tab is open.
    fn render_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.tabs.active().is_none() {
            return self.render_start(window, cx);
        }
        self.start = None;
        match self.tabs.active() {
            Some(tab) => self.render_grid(tab, window, cx).into_any_element(),
            None => div().into_any_element(),
        }
    }

    /// The way from the page of the last frame to the page of the open tab, while it lasts.
    fn turn_of_pages(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<PageTurn> {
        let open = self.tabs.active().map(WorkspaceTab::id);
        if self.motion.is_new(open) {
            self.hide_passwords(cx);
        }
        let open = open.zip(self.tabs.active_index());
        let now = cx.background_executor().now();
        let turn = self.motion.show(open, now, cx.reduce_motion());
        if let Some((_, index)) = open
            && let Some(since) = self.motion.places_move_since(now)
        {
            // The strip's first child is the plate under the tabs; folding places are in it too.
            let folding = self.motion.closing.iter();
            let before = folding.filter(|closed| closed.index <= index).count();
            self.row.glide.show(1 + before + index, since, cx);
        }
        if turn.is_some() {
            window.request_animation_frame();
        }
        turn
    }

    /// The page that gives way, where it stood and as large, so nothing in it is laid out anew.
    /// It is under a sheet that takes the pointer.
    fn render_leaving(
        &self,
        turn: &PageTurn,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let tab = self.tabs.iter().find(|tab| tab.id() == turn.from)?;
        let now = cx.background_executor().now();
        let place = turn.place;
        let page = div()
            .absolute()
            .left(place.left() - LEAVES * (turn.side * turn.share(now)))
            .top(place.top())
            .w(place.size.width)
            .h(place.size.height)
            .opacity(turn.leaving(now))
            .child(self.render_grid(tab, window, cx));
        let sheet = div().absolute().inset_0().occlude();
        Some(div().absolute().inset_0().child(page).child(sheet))
    }
}
