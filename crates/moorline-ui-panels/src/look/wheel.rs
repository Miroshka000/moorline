use super::list_glide::ListGlide;
use super::plate::under_everything;
use gpui::{
    Along as _, App, Axis, Bounds, DispatchPhase, Div, Element, ElementId, GlobalElementId, Hitbox,
    HitboxBehavior, InspectorElementId, InteractiveElement as _, IntoElement, LayoutId,
    ParentElement as _, Pixels, RenderOnce, ScrollEvent, ScrollHandle, Stateful,
    StatefulInteractiveElement as _, Window, px,
};
use std::panic::Location;

/// How many times further the wheel sends a row than a list: its items are wider than a line is
/// high.
const ACROSS: f32 = 2.;

/// `list`, scrolled up and down. The jumps of a mouse wheel turn into one glide; a touchpad,
/// which moves smoothly by itself, is left alone.
pub fn soft_scroll(list: Stateful<Div>) -> SoftScroll {
    SoftScroll { list, scroll: None }
}

/// See [`soft_scroll`].
#[derive(IntoElement)]
pub struct SoftScroll {
    list: Stateful<Div>,
    scroll: Option<ScrollHandle>,
}

impl SoftScroll {
    /// The handle of who moves the list from elsewhere.
    pub fn track(mut self, scroll: &ScrollHandle) -> Self {
        self.scroll = Some(scroll.clone());
        self
    }
}

impl RenderOnce for SoftScroll {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scroll = self.scroll.take().unwrap_or_else(|| {
            let list = self.list.interactivity().element_id.clone();
            let key = list.unwrap_or(ElementId::Name("soft-scroll".into()));
            window
                .use_keyed_state(key, cx, |_, _| ScrollHandle::new())
                .read(cx)
                .clone()
        });
        let wheel = SoftWheel::new(&scroll);
        self.list
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .child(wheel)
    }
}

/// Glides a list instead of letting the wheel jump. It goes last into the list, or next to it:
/// then a list inside of this one is asked first.
pub struct SoftWheel {
    glide: ListGlide,
    /// Whose list it is keeps the glide from frame to frame; the wheel does otherwise.
    is_kept: bool,
}

impl SoftWheel {
    /// The wheel over the list that tracks `scroll`, up and down.
    pub fn new(scroll: &ScrollHandle) -> Self {
        Self {
            glide: ListGlide::new(scroll, Axis::Vertical),
            is_kept: false,
        }
    }

    /// The wheel over a list that others send somewhere too.
    pub fn of(glide: &ListGlide) -> Self {
        Self {
            glide: glide.clone(),
            is_kept: true,
        }
    }
}

/// How far `event` sends a list along its way. A plain wheel turns up and down only, and moves a
/// row sideways then.
fn turned(event: &ScrollEvent, along: Axis, line_height: Pixels) -> Pixels {
    let delta = event.delta.pixel_delta(line_height);
    match along {
        Axis::Vertical => delta.y,
        Axis::Horizontal if delta.x == px(0.) => delta.y * ACROSS,
        Axis::Horizontal => delta.along(along) * ACROSS,
    }
}

impl Element for SoftWheel {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        Some(ElementId::Name("soft-wheel".into()))
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    /// Before the list is placed, so this frame shows it where the glide is now.
    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        if let Some(id) = id.filter(|_| !self.is_kept) {
            let fresh = &mut self.glide;
            window.with_element_state(id, |kept: Option<ListGlide>, _| {
                let kept = kept.unwrap_or_else(|| fresh.clone());
                fresh.going_with(&kept);
                ((), kept)
            });
        }
        if self.glide.go_on(cx.background_executor().now()) {
            window.request_animation_frame();
        }
        (window.request_layout(under_everything(), [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        _: &mut App,
    ) -> Hitbox {
        window.insert_hitbox(self.glide.scroll().bounds(), HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        _: &mut App,
    ) {
        let (glide, hitbox) = (self.glide.clone(), hitbox.clone());
        let (view, line_height) = (window.current_view(), window.line_height());
        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
            if phase != DispatchPhase::Capture || !hitbox.should_handle_scroll(window) {
                return;
            }
            let now = cx.background_executor().now();
            glide.is_in_hand(now);
            // A touchpad is smooth by itself, and without motion the wheel jumps as it always did.
            if event.delta.precise() || cx.reduce_motion() {
                return;
            }
            let delta = turned(event, glide.along(), line_height);
            if delta != px(0.) && glide.turn(delta, now) {
                cx.stop_propagation();
                cx.notify(view);
            }
        });
    }
}
