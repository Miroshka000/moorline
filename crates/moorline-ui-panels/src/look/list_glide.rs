use super::motion::{gliding, spring};
use super::spring_value::SpringValue;
use gpui::{Along as _, App, Axis, Pixels, ScrollHandle, SpringConfig, px};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

/// How long the way of one notch of the wheel feels.
const NOTCH: (f32, f32) = (0.3, 1.);
/// How much of its neighbours shows next to an item that is brought into sight: there is more.
const PEEK: Pixels = px(28.);

/// Where a list glides to: shared by the wheel over it ([`super::SoftWheel`]) and by whoever
/// brings one of its items into sight. Clones are the same glide.
#[derive(Clone)]
pub struct ListGlide {
    scroll: ScrollHandle,
    along: Axis,
    way: Rc<RefCell<Option<Way>>>,
    /// When the wheel or a touchpad moved the list last.
    by_hand: Rc<Cell<Option<Instant>>>,
}

/// A glide that has not arrived yet.
struct Way {
    offset: SpringValue,
    to: Pixels,
    spring: SpringConfig,
    /// What the glide set last. Somebody else who moves the list (its scrollbar, the keyboard)
    /// ends the glide.
    set: Pixels,
}

impl ListGlide {
    /// The glide of the list that tracks `scroll`, up and down or to the sides.
    pub fn new(scroll: &ScrollHandle, along: Axis) -> Self {
        Self {
            scroll: scroll.clone(),
            along,
            way: Rc::default(),
            by_hand: Rc::default(),
        }
    }

    /// What the list tracks.
    pub fn scroll(&self) -> &ScrollHandle {
        &self.scroll
    }

    pub(super) fn along(&self) -> Axis {
        self.along
    }

    /// The wheel or a touchpad moves the list.
    pub(super) fn is_in_hand(&self, now: Instant) {
        self.by_hand.set(Some(now));
    }

    /// The same list on the way `kept` is on.
    pub(super) fn going_with(&mut self, kept: &Self) {
        self.way = Rc::clone(&kept.way);
    }

    /// Glides until the child number `item` is in sight, going by where it was drawn last; it is
    /// there at once where the system asks for less motion. Whoever has moved the list by hand
    /// after `asked` looks for something else and is left alone.
    pub fn show(&self, item: usize, asked: Instant, cx: &App) {
        if self.by_hand.get().is_some_and(|moved| moved > asked) {
            return;
        }
        if cx.reduce_motion() {
            return self.scroll.scroll_to_item(item);
        }
        let now = cx.background_executor().now();
        let Some(bounds) = self.scroll.bounds_for_item(item) else {
            return;
        };
        let list = self.scroll.bounds();
        let start = (bounds.origin - list.origin).along(self.along);
        let end = start + bounds.size.along(self.along);
        let at = self.heads_for();
        let to = in_sight(at, start, end, list.size.along(self.along));
        self.head_for(self.within(to), gliding(), now);
    }

    /// Moves the list on; `true` while it glides.
    pub(super) fn go_on(&self, now: Instant) -> bool {
        let mut way = self.way.borrow_mut();
        let Some(going) = way.as_mut() else {
            return false;
        };
        if (self.offset() - going.set).abs() > px(1.) {
            *way = None;
            return false;
        }
        let to = f32::from(self.within(going.to));
        going.offset.follow(to, going.spring, now);
        going.set = px(going.offset.get());
        let at = self.scroll.offset();
        let set = going.set;
        self.scroll.set_offset(at.apply_along(self.along, |_| set));
        let moving = going.offset.is_moving();
        if !moving {
            *way = None;
        }
        moving
    }

    /// The wheel turned by `delta`; `false` when the list is at its end that way.
    pub(super) fn turn(&self, delta: Pixels, now: Instant) -> bool {
        let from = self.heads_for();
        let to = self.within(from + delta);
        if to == from {
            return self.way.borrow().is_some();
        }
        self.head_for(to, notch(), now);
        true
    }

    fn head_for(&self, to: Pixels, spring: SpringConfig, now: Instant) {
        let at = self.offset();
        let mut way = self.way.borrow_mut();
        if way.is_none() && to == at {
            return;
        }
        let going = way.get_or_insert_with(|| Way {
            offset: SpringValue::pixels(f32::from(at)),
            to,
            spring,
            set: at,
        });
        (going.to, going.spring) = (to, spring);
        going.offset.follow(f32::from(to), spring, now);
    }

    /// Where the list is, or where it will be.
    fn heads_for(&self) -> Pixels {
        let way = self.way.borrow();
        way.as_ref().map_or_else(|| self.offset(), |way| way.to)
    }

    fn offset(&self) -> Pixels {
        self.scroll.offset().along(self.along)
    }

    fn within(&self, offset: Pixels) -> Pixels {
        let most = self.scroll.max_offset().along(self.along);
        offset.max(-most).min(px(0.))
    }
}

fn notch() -> SpringConfig {
    spring(NOTCH.0, NOTCH.1)
}

/// The offset nearest to `at` that shows all from `start` to `end` in a list that has `room`; the
/// start when that is too much.
fn in_sight(at: Pixels, start: Pixels, end: Pixels, room: Pixels) -> Pixels {
    at.min(room - end - PEEK).max(PEEK - start)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(at: f32, item: (f32, f32), room: f32) -> f32 {
        in_sight(px(at), px(item.0), px(item.1), px(room)).into()
    }

    #[test]
    fn an_item_comes_into_sight_with_a_little_of_its_neighbours() {
        let peek = f32::from(PEEK);
        assert_eq!(seen(-100., (300., 400.), 500.), -100., "it is in sight");
        assert_eq!(seen(0., (900., 1000.), 500.), -500. - peek);
        assert_eq!(seen(-600., (300., 400.), 500.), peek - 300.);
        assert_eq!(seen(0., (300., 900.), 500.), peek - 300., "its start");
    }
}
