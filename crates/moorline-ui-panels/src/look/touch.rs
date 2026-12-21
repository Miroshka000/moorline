use super::motion::warming;
use super::spring_value::SpringValue;
use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, Pixels, Window,
};
use std::cell::Cell;
use std::panic::Location;
use std::rc::Rc;

/// Whether the pointer is over a row, for the things in it that show only then. The row's
/// [`Plate`](super::Plate) says it; it goes first into the row, so it is painted before them.
#[derive(Clone, Default)]
pub struct Touch(Rc<Cell<bool>>);

impl Touch {
    pub(super) fn tell(&self, touched: bool) {
        self.0.set(touched);
    }

    /// Something that comes and goes with the pointer: `shown` gets how much of it shows, from 0
    /// to 1. With `held` it shows without the pointer too.
    pub fn follow<E: IntoElement>(
        &self,
        id: impl Into<ElementId>,
        held: bool,
        shown: impl FnOnce(f32) -> E + 'static,
    ) -> Touched {
        Touched {
            id: id.into(),
            touch: self.clone(),
            held,
            shown: Some(Box::new(move |share| shown(share).into_any_element())),
        }
    }
}

/// See [`Touch::follow`].
pub struct Touched {
    id: ElementId,
    touch: Touch,
    held: bool,
    shown: Option<Box<dyn FnOnce(f32) -> AnyElement>>,
}

impl Element for Touched {
    type RequestLayoutState = Option<AnyElement>;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    /// Built from what the last frame knew about the pointer: one frame late cannot be seen.
    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Option<AnyElement>) {
        let at_first = SpringValue::share(f32::from(self.held));
        let share = id.map_or(at_first, |id| {
            window.with_element_state(id, |share: Option<SpringValue>, _| {
                let share = share.unwrap_or(at_first);
                (share, share)
            })
        });
        let mut child = self.shown.take().map(|shown| shown(share.clamped()));
        let layout = match &mut child {
            Some(child) => child.request_layout(window, cx),
            None => window.request_layout(gpui::Style::default(), [], cx),
        };
        (layout, child)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        child: &mut Option<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(child) = child {
            child.prepaint(window, cx);
        }
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        child: &mut Option<AnyElement>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(child) = child {
            child.paint(window, cx);
        }
        let Some(id) = id else {
            return;
        };
        let over = self.held || self.touch.0.get();
        let (now, still) = (cx.background_executor().now(), cx.reduce_motion());
        window.with_element_state(id, |share: Option<SpringValue>, window| {
            let mut share = share.unwrap_or(SpringValue::share(0.));
            let before = share.get();
            if still {
                share.jump(f32::from(over));
            } else {
                share.follow(f32::from(over), warming(over), now);
            }
            if share.is_moving() || share.get() != before {
                window.request_animation_frame();
            }
            ((), share)
        });
    }
}
