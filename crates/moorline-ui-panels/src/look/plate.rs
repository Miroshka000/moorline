use super::blend::blend;
use super::plate_motion::{PlateMotion, listen_for_presses};
use super::touch::Touch;
use gpui::{
    App, BorderStyle, Bounds, Corners, DispatchPhase, Edges, Element, ElementId, GlobalElementId,
    Hitbox, HitboxBehavior, Hsla, InspectorElementId, LayoutId, MouseExitEvent, MouseMoveEvent,
    Pixels, Position, Style, Window, px, quad,
};
use std::panic::Location;

/// How far a pressed plate sinks on every side.
const SINK: Pixels = px(1.5);

/// The background of something that can be pressed: put it first into an element, it fills it.
/// The plate warms up as soon as the pointer is over it and cools down slowly when it leaves, so
/// a pointer that crosses a list leaves a short trail; pressed, it sinks a little and springs
/// back. A press belongs to the innermost plate under the pointer: a button in a row does not
/// press the row.
pub struct Plate {
    id: ElementId,
    rest: Hsla,
    warm: Hsla,
    pressed: Hsla,
    corners: Corners<Pixels>,
    inset: Edges<Pixels>,
    edge: Option<(Pixels, Hsla)>,
    sinks: bool,
    asleep: bool,
    touch: Option<Touch>,
}

impl Plate {
    /// A plate without a color of its own that shows `warm` under the pointer.
    pub fn new(id: impl Into<ElementId>, warm: Hsla) -> Self {
        Self {
            id: id.into(),
            rest: warm.opacity(0.),
            warm,
            pressed: warm,
            corners: Corners::default(),
            inset: Edges::default(),
            edge: None,
            sinks: false,
            asleep: false,
            touch: None,
        }
    }

    /// Its color while nobody touches it. A change of it (a row is selected) fades too.
    pub fn rest(mut self, color: Hsla) -> Self {
        self.rest = color;
        self
    }

    /// Its color while it is pressed; it sinks then.
    pub fn pressed(mut self, color: Hsla) -> Self {
        self.pressed = color;
        self.sinks = true;
        self
    }

    /// How round its corners are.
    pub fn round(mut self, corners: impl Into<Corners<Pixels>>) -> Self {
        self.corners = corners.into();
        self
    }

    /// It is painted this far inside of what it is put into; the pointer is felt all over it.
    pub fn inset(mut self, inset: Edges<Pixels>) -> Self {
        self.inset = inset;
        self
    }

    /// A line around it.
    pub fn edge(mut self, width: Pixels, color: Hsla) -> Self {
        self.edge = Some((width, color));
        self
    }

    /// It does not react: what it belongs to cannot be pressed now.
    pub fn asleep(mut self, asleep: bool) -> Self {
        self.asleep = asleep;
        self
    }

    /// Tells `touch` whether the pointer is over it, for what shows only then.
    pub fn tells(mut self, touch: &Touch) -> Self {
        self.touch = Some(touch.clone());
        self
    }

    fn paint_at(&self, bounds: Bounds<Pixels>, motion: &PlateMotion, window: &mut Window) {
        let depth = motion.depth.get();
        let warm = blend(motion.rest.color(), self.warm, motion.warmth.clamped());
        let color = blend(warm, self.pressed, depth.clamp(0., 1.));
        let sink = if self.sinks { SINK * depth } else { px(0.) };
        let sunk = bounds.extend(self.inset.map(|inset| -(*inset + sink)));
        let (width, edge) = self.edge.unwrap_or((px(0.), color.opacity(0.)));
        window.paint_quad(quad(
            sunk,
            self.corners,
            color,
            width,
            edge,
            BorderStyle::Solid,
        ));
    }

    /// Asks for a new frame when the pointer comes or leaves, and minds the mouse button.
    fn listen(&self, hitbox: &Hitbox, motion: &PlateMotion, lit: bool, window: &mut Window) {
        let view = window.current_view();
        let (over, away) = (hitbox.clone(), motion.away.clone());
        window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture {
                let back = away.replace(false);
                if back || over.is_hovered(window) != lit {
                    cx.notify(view);
                }
            }
        });
        let away = motion.away.clone();
        window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture && lit {
                away.set(true);
                cx.notify(view);
            }
        });
        if self.sinks {
            listen_for_presses(hitbox, &motion.held, view, window);
        }
    }
}

impl Element for Plate {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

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
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        _: &mut App,
    ) -> Hitbox {
        window.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(id) = id else {
            return;
        };
        let over = !self.asleep && !cx.has_active_drag() && hitbox.is_hovered(window);
        window.with_element_state(id, |motion: Option<PlateMotion>, window| {
            let mut motion = motion.unwrap_or_else(|| PlateMotion::new(self.rest));
            let lit = over && !motion.away.get();
            if let Some(touch) = &self.touch {
                touch.tell(lit);
            }
            if motion.go_on(lit, self.rest, cx) {
                window.request_animation_frame();
            }
            self.paint_at(bounds, &motion, window);
            if !self.asleep {
                self.listen(hitbox, &motion, lit, window);
            }
            ((), motion)
        });
    }
}

/// Takes no room and fills what it is put into.
pub(super) fn under_everything() -> Style {
    Style {
        position: Position::Absolute,
        inset: Edges::all(px(0.).into()),
        ..Style::default()
    }
}
