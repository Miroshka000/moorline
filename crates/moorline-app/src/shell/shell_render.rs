//! Drawing the window: the unlock screen or the workspace, and the boat's way between them.

use super::{AppShell, Course, Crossing, Voyage};
use crate::brand::{Harbor, HarborLayout};
use crate::unlock::UnlockView;
use gpui::{
    AnyElement, Context, Div, Entity, InteractiveElement as _, IntoElement, ParentElement, Render,
    Styled, Window, canvas, deferred, div,
};
use gpui_component::ActiveTheme as _;
use moorline_ui_panels::look::ease_both;

/// The boat sails over everything, the palette included.
const CROSSING_LAYER: usize = 2;
/// The form on the quay shows from the start of the way home, after this share of it in full.
const QUAY_SHOWS: f32 = 0.3;

impl AppShell {
    /// Starts the boat on its way, unless the system asks for less motion.
    pub(super) fn set_out(&mut self, course: Course, harbor: Harbor, cx: &Context<Self>) {
        self.crossing = (!cx.reduce_motion()).then(|| Crossing::new(course, harbor));
        self.corner_is_free = false;
    }

    /// How far the boat is now, while it is on its way. Whoever waits for it hears of it here:
    /// the small boat in the corner when the wave passes it, the quay when the boat is home.
    fn sail_on(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<(Crossing, f32)> {
        let crossing = self.crossing.as_mut()?;
        let share = crossing.go_on(cx.background_executor().now());
        let crossing = *crossing;
        let Some(share) = share else {
            self.arrive(cx);
            return None;
        };
        if crossing.frees_corner(share)
            && !std::mem::replace(&mut self.corner_is_free, true)
            && let Some(workspace) = &self.workspace
        {
            workspace.update(cx, |workspace, cx| workspace.rock_boat(cx));
        }
        window.request_animation_frame();
        Some((crossing, share))
    }

    /// The boat is where it was going.
    fn arrive(&mut self, cx: &mut Context<Self>) {
        self.crossing = None;
        self.quay = None;
        if let Some(unlock) = &self.unlock {
            let mut harbor = Harbor::default();
            Voyage::dock(&mut harbor);
            unlock.update(cx, |unlock, cx| unlock.moor(harbor, cx));
        }
    }

    /// The sea and the boat over everything. On the way out they take the pointer until the boat
    /// is gone; on the way home the form can be used at once.
    fn render_sea(crossing: Crossing, share: f32) -> AnyElement {
        let sea = canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                let voyage = crossing.voyage(share, bounds.size);
                voyage.paint(cx.theme(), window);
            },
        );
        let over = div().absolute().inset_0().child(sea.size_full());
        let over = match crossing.course {
            Course::Out => over.occlude(),
            Course::Home => over,
        };
        deferred(over)
            .with_priority(CROSSING_LAYER)
            .into_any_element()
    }

    /// The part of the unlock screen the sea does not belong to.
    fn render_quay(unlock: &Entity<UnlockView>, shown: f32, window: &Window) -> Div {
        let size = window.viewport_size();
        let whole = div()
            .absolute()
            .top_0()
            .right_0()
            .h_full()
            .w(size.width)
            .opacity(shown)
            .child(unlock.clone());
        div()
            .absolute()
            .top_0()
            .right_0()
            .bottom_0()
            .w(HarborLayout::of(size).quay_width)
            .overflow_hidden()
            .child(whole)
    }
}

impl Render for AppShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sailing = self.sail_on(window, cx);
        let theme = cx.theme();
        let root = div()
            .relative()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_sm();
        let workspace = self.workspace.clone().filter(|_| self.unlock.is_none());
        let Some((crossing, share)) = sailing else {
            return root.children(workspace).children(self.unlock.clone());
        };
        let quay = match crossing.course {
            Course::Out => self.quay.as_ref().filter(|_| crossing.shows_quay(share)),
            Course::Home => self.unlock.as_ref(),
        };
        let shown = match crossing.course {
            Course::Out => 1.,
            Course::Home => ease_both(share / QUAY_SHOWS),
        };
        root.children(workspace)
            .children(quay.map(|quay| Self::render_quay(quay, shown, window)))
            .child(Self::render_sea(crossing, share))
    }
}
