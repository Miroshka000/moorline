use super::berth::{Berth, Chosen};
use super::glider_way::Way;
use super::plate::under_everything;
use gpui::{
    App, Bounds, ContentMask, Corners, Edges, Element, ElementId, GlobalElementId, Hsla,
    InspectorElementId, LayoutId, Pixels, Window, fill,
};
use std::panic::Location;

/// The plate under the chosen one of several (see [`Berth`]). When another one is chosen it
/// glides there: the edge in front goes ahead, the one behind follows, so it stretches a little
/// on its way. Where the chosen one only moves (the list scrolls, the window is resized) the
/// plate sticks to it.
pub struct Glider {
    id: ElementId,
    berth: Berth,
    color: Hsla,
    corners: Corners<Pixels>,
    /// How far inside the chosen one its edges are.
    inset: Edges<Pixels>,
    line: Option<Pixels>,
}

impl Glider {
    pub(super) fn new(id: ElementId, berth: Berth, color: Hsla) -> Self {
        Self {
            id,
            berth,
            color,
            corners: Corners::default(),
            inset: Edges::default(),
            line: None,
        }
    }

    /// How round its corners are.
    pub fn round(mut self, corners: impl Into<Corners<Pixels>>) -> Self {
        self.corners = corners.into();
        self
    }

    /// Its edges stand this far inside the chosen one.
    pub fn inset(mut self, inset: Edges<Pixels>) -> Self {
        self.inset = inset;
        self
    }

    /// Only a line of this height along the lower edge.
    pub fn underline(mut self, height: Pixels) -> Self {
        self.line = Some(height);
        self
    }

    fn target(&self) -> Option<Chosen> {
        let chosen = self.berth.chosen()?;
        let mut place = chosen.place.extend(self.inset.map(|inset| -*inset));
        if let Some(height) = self.line {
            place.origin.y = place.bottom() - height;
            place.size.height = height;
        }
        Some(Chosen { place, ..chosen })
    }

    fn paint_at(&self, place: Bounds<Pixels>, shown: f32, window: &mut Window) {
        if shown > 0. {
            let color = self.color.opacity(shown);
            window.paint_quad(fill(place, color).corner_radii(self.corners));
        }
    }
}

impl Element for Glider {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (window.request_layout(under_everything(), [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }

    /// Everything is laid out by now, so the chosen one has said where it stands.
    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(id) = id else {
            return;
        };
        let (now, still) = (cx.background_executor().now(), cx.reduce_motion());
        window.with_element_state(id, |way: Option<Way>, window| {
            let mut way = way.unwrap_or_else(Way::new);
            way.go_on(self.target(), now, still);
            if way.is_moving() {
                window.request_animation_frame();
            }
            if let Some((place, share)) = &way.left {
                self.paint_at(*place, share.clamped(), window);
            }
            let seen_in = ContentMask {
                bounds: way.seen_in,
            };
            window.with_content_mask(Some(seen_in), |window| {
                self.paint_at(way.last, way.shown.clamped(), window);
            });
            ((), way)
        });
    }
}
