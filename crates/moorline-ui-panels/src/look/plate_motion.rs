//! What a [`Plate`](super::Plate) remembers from frame to frame, and whose press it is.

use super::blend::blend;
use super::motion::{gliding, pressing, warming};
use super::spring_value::SpringValue;
use gpui::{
    App, DispatchPhase, EntityId, Hitbox, Hsla, MouseButton, MouseDownEvent, MouseUpEvent, Window,
};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

/// What a plate remembers between two frames.
pub(super) struct PlateMotion {
    /// How much of the pointer it feels, and how far it is pressed in.
    pub warmth: SpringValue,
    pub depth: SpringValue,
    pub rest: ColorFade,
    /// The mouse button is down on it.
    pub held: Rc<Cell<bool>>,
    /// The pointer left the window over it: gpui goes on to call it hovered.
    pub away: Rc<Cell<bool>>,
}

impl PlateMotion {
    pub fn new(rest: Hsla) -> Self {
        Self {
            warmth: SpringValue::share(0.),
            depth: SpringValue::share(0.),
            rest: ColorFade::new(rest),
            held: Rc::default(),
            away: Rc::default(),
        }
    }

    /// Goes on to now; `true` while another frame would look different.
    pub fn go_on(&mut self, lit: bool, rest: Hsla, cx: &App) -> bool {
        let now = cx.background_executor().now();
        let (warmth, depth) = (f32::from(lit), f32::from(lit && self.held.get()));
        if cx.reduce_motion() {
            self.warmth.jump(warmth);
            self.depth.jump(0.);
            self.rest = ColorFade::new(rest);
            return false;
        }
        self.warmth.follow(warmth, warming(lit), now);
        self.depth.follow(depth, pressing(depth > 0.), now);
        self.rest.follow(rest, now);
        self.warmth.is_moving() || self.depth.is_moving() || self.rest.share.is_moving()
    }
}

/// A color on its way to another one.
pub(super) struct ColorFade {
    from: Hsla,
    to: Hsla,
    share: SpringValue,
}

impl ColorFade {
    fn new(color: Hsla) -> Self {
        Self {
            from: color,
            to: color,
            share: SpringValue::share(1.),
        }
    }

    pub fn color(&self) -> Hsla {
        blend(self.from, self.to, self.share.clamped())
    }

    fn follow(&mut self, color: Hsla, now: Instant) {
        if color != self.to {
            self.from = self.color();
            self.to = color;
            self.share.jump(0.);
        }
        self.share.follow(1., gliding(), now);
    }
}

thread_local! {
    /// Whether a plate has already taken the press that is being handled; the innermost one is
    /// asked first.
    static PRESS_IS_TAKEN: Cell<bool> = const { Cell::new(false) };
}

/// Minds the mouse button over a plate that can be pressed.
pub(super) fn listen_for_presses(
    hitbox: &Hitbox,
    held: &Rc<Cell<bool>>,
    view: EntityId,
    window: &mut Window,
) {
    let (over, down) = (hitbox.clone(), held.clone());
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture {
            PRESS_IS_TAKEN.set(false);
        } else if event.button == MouseButton::Left
            && over.is_hovered(window)
            && !PRESS_IS_TAKEN.replace(true)
        {
            down.set(true);
            cx.notify(view);
        }
    });
    let held = held.clone();
    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture && held.replace(false) {
            cx.notify(view);
        }
    });
}
