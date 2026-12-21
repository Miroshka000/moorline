use super::motion::gliding;
use super::spring_value::SpringValue;
use gpui::{
    AnyElement, App, AvailableSpace, Axis, Bounds, ContentMask, Element, ElementId,
    GlobalElementId, InspectorElementId, IntoElement, LayoutId, ParentElement as _, Pixels, Size,
    Style, Styled as _, Window, px, relative, size,
};
use gpui_component::{h_flex, v_flex};
use std::panic::Location;

/// Makes room for something that comes and goes: the room opens to the height of its child,
/// follows that height when it changes, and closes when the child is gone, so what stands below
/// never jumps. Keep it in the tree without a child too, or there is nothing to open from.
pub struct Unfold {
    id: ElementId,
    child: Option<AnyElement>,
    open: bool,
    from_nothing: bool,
    along: Axis,
}

/// The room of `child`, open while there is one.
pub fn unfold(id: impl Into<ElementId>, child: Option<impl IntoElement>) -> Unfold {
    Unfold {
        id: id.into(),
        open: child.is_some(),
        child: child.map(IntoElement::into_any_element),
        from_nothing: false,
        along: Axis::Vertical,
    }
}

impl Unfold {
    /// It opens from nothing even where it is drawn for the first time (a new item of a list).
    pub fn from_nothing(mut self) -> Self {
        self.from_nothing = true;
        self
    }

    /// It opens to the side: the child stands on the lower edge of a row and is as wide as it
    /// likes.
    pub fn sideways(mut self) -> Self {
        self.along = Axis::Horizontal;
        self
    }

    /// The child is on its way out: it still shows while the room closes over it.
    pub fn closing(mut self) -> Self {
        self.open = false;
        self
    }

    /// Goes on to now; `None` when the child stands as it is, without a room around it.
    fn go_on(&self, id: &GlobalElementId, window: &mut Window, cx: &App) -> Option<Pixels> {
        if cx.reduce_motion() {
            return None;
        }
        let now = cx.background_executor().now();
        window.with_element_state(id, |room: Option<Room>, window| {
            let first = room.is_none();
            let mut room = room.unwrap_or_default();
            if first && self.open && !self.from_nothing {
                return (None, room);
            }
            let target = if self.open { room.natural } else { px(0.) };
            room.length.follow(f32::from(target), gliding(), now);
            if room.length.is_moving() {
                window.request_animation_frame();
            }
            (Some(px(room.length.get().max(0.))), room)
        })
    }

    fn style(&self, length: Pixels) -> Style {
        let mut style = Style {
            flex_shrink: 0.,
            ..Style::default()
        };
        (style.size.width, style.size.height) = match self.along {
            Axis::Vertical => (relative(1.).into(), length.into()),
            Axis::Horizontal => (length.into(), relative(1.).into()),
        };
        style
    }

    /// `child` in a frame as large as the room is across, and the space it is laid out in. Laid
    /// out without the frame, it would be only as large as it has to.
    fn framed(&self, child: AnyElement, room: Size<Pixels>) -> (AnyElement, Size<AvailableSpace>) {
        match self.along {
            Axis::Vertical => (
                v_flex().w(room.width).child(child).into_any_element(),
                size(
                    AvailableSpace::Definite(room.width),
                    AvailableSpace::MinContent,
                ),
            ),
            Axis::Horizontal => (
                h_flex()
                    .h(room.height)
                    .items_end()
                    .child(child)
                    .into_any_element(),
                size(
                    AvailableSpace::MaxContent,
                    AvailableSpace::Definite(room.height),
                ),
            ),
        }
    }

    fn length_of(&self, size: Size<Pixels>) -> Pixels {
        match self.along {
            Axis::Vertical => size.height,
            Axis::Horizontal => size.width,
        }
    }
}

/// What it remembers between two frames.
struct Room {
    /// Its height, or its width when it opens to the side.
    length: SpringValue,
    /// What the child took as it was laid out last.
    natural: Pixels,
}

impl Default for Room {
    fn default() -> Self {
        Self {
            length: SpringValue::pixels(0.),
            natural: px(0.),
        }
    }
}

/// How it was laid out in this frame.
pub enum RoomLayout {
    /// The child stands as it is.
    Plain,
    /// The child is cut to the room.
    Cut,
}

impl Element for Unfold {
    type RequestLayoutState = RoomLayout;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, RoomLayout) {
        let length = id.and_then(|id| self.go_on(id, window, cx));
        if let (None, Some(child), true) = (length, &mut self.child, self.open) {
            return (child.request_layout(window, cx), RoomLayout::Plain);
        }
        let style = self.style(length.unwrap_or_default());
        (window.request_layout(style, [], cx), RoomLayout::Cut)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut RoomLayout,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (Some(mut child), Some(id)) = (self.child.take(), id) else {
            return;
        };
        let natural = match layout {
            RoomLayout::Plain => {
                child.prepaint(window, cx);
                self.length_of(bounds.size)
            }
            RoomLayout::Cut => {
                let (framed, space) = self.framed(child, bounds.size);
                child = framed;
                let natural = self.length_of(child.layout_as_root(space, window, cx));
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    child.prepaint_at(bounds.origin, window, cx);
                });
                natural
            }
        };
        self.child = Some(child);
        if cx.reduce_motion() {
            return;
        }
        window.with_element_state(id, |room: Option<Room>, window| {
            let mut room = room.unwrap_or_default();
            if matches!(layout, RoomLayout::Plain) {
                room.length.jump(f32::from(natural));
            } else if natural != room.natural {
                window.request_animation_frame();
            }
            room.natural = natural;
            ((), room)
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut RoomLayout,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(child) = &mut self.child else {
            return;
        };
        match layout {
            RoomLayout::Plain => child.paint(window, cx),
            RoomLayout::Cut => window.with_content_mask(Some(ContentMask { bounds }), |window| {
                child.paint(window, cx);
            }),
        }
    }
}
