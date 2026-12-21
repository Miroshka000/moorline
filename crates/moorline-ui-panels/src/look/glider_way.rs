//! The way of a [`Glider`](super::Glider) from one chosen one to the next.

use super::berth::Chosen;
use super::motion::{gliding, leading};
use super::spring_value::SpringValue;
use gpui::{Bounds, Pixels, point, px};
use std::time::Instant;

/// Farther than this it does not fly across the window: it fades out here and in there.
const FARTHEST: Pixels = px(420.);

/// What the plate remembers between two frames.
pub(super) struct Way {
    key: Option<u64>,
    /// How far its edges (top, right, bottom, left) still are from their places, in pixels.
    behind: [SpringValue; 4],
    /// Which of them are in front on this way.
    in_front: [bool; 4],
    pub shown: SpringValue,
    /// Where it is in this frame.
    pub last: Bounds<Pixels>,
    /// What of the window the plate can be seen in, now and where it set out from.
    pub seen_in: Bounds<Pixels>,
    left_from: Bounds<Pixels>,
    /// Where it fades out after a way too long to fly.
    pub left: Option<(Bounds<Pixels>, SpringValue)>,
}

impl Way {
    pub fn new() -> Self {
        Self {
            key: None,
            behind: [SpringValue::pixels(0.); 4],
            in_front: [false; 4],
            shown: SpringValue::share(0.),
            last: Bounds::default(),
            seen_in: Bounds::default(),
            left_from: Bounds::default(),
            left: None,
        }
    }

    /// Goes on to `now` towards `target`; the plate's place in this frame.
    pub fn go_on(&mut self, target: Option<Chosen>, now: Instant, still: bool) {
        if let Some(chosen) = target {
            if self.key != Some(chosen.key) {
                self.left_from = self.seen_in;
                self.set_out(chosen.key, chosen.place, now, still);
            }
            self.last = self.settle(chosen.place, now, still);
            self.seen_in = match self.is_on_its_way() {
                true => self.left_from.union(&chosen.seen_in),
                false => chosen.seen_in,
            };
        } else {
            self.key = None;
        }
        let shown = f32::from(target.is_some());
        if still {
            self.shown.jump(shown);
            self.left = None;
        } else {
            self.shown.follow(shown, gliding(), now);
        }
        if let Some((_, share)) = &mut self.left {
            share.follow(0., gliding(), now);
        }
        self.left.take_if(|(_, share)| !share.is_moving());
    }

    /// Another one was chosen: from where the plate was painted last to `place`.
    fn set_out(&mut self, key: u64, place: Bounds<Pixels>, now: Instant, still: bool) {
        let from = self.last;
        let was_shown = self.shown.get() > 0.01 && (self.key.is_some() || self.shown.is_moving());
        self.key = Some(key);
        if still || !was_shown {
            self.behind = [SpringValue::pixels(0.); 4];
            return;
        }
        let way = place.center() - from.center();
        if way.x.abs() + way.y.abs() > FARTHEST {
            self.left = Some((from, self.shown));
            self.shown = SpringValue::share(0.);
            self.behind = [SpringValue::pixels(0.); 4];
            return;
        }
        let none = px(0.);
        self.in_front = [way.y < none, way.x > none, way.y > none, way.x < none];
        let (was, is) = (edges(from), edges(place));
        for (edge, (was, is)) in self.behind.iter_mut().zip(was.into_iter().zip(is)) {
            edge.carry_to(f32::from(was - is), now);
        }
    }

    fn settle(&mut self, place: Bounds<Pixels>, now: Instant, still: bool) -> Bounds<Pixels> {
        for (edge, in_front) in self.behind.iter_mut().zip(self.in_front) {
            if still {
                edge.jump(0.);
            } else {
                edge.follow(0., if in_front { leading() } else { gliding() }, now);
            }
        }
        let behind = self.behind.map(|edge| px(edge.get()));
        let places = edges(place);
        let [top, right, bottom, left] = std::array::from_fn(|edge| places[edge] + behind[edge]);
        Bounds::from_corners(point(left, top), point(right.max(left), bottom.max(top)))
    }

    fn is_on_its_way(&self) -> bool {
        self.behind.iter().any(SpringValue::is_moving)
    }

    pub fn is_moving(&self) -> bool {
        self.shown.is_moving() || self.left.is_some() || self.is_on_its_way()
    }
}

/// Top, right, bottom and left.
fn edges(place: Bounds<Pixels>) -> [Pixels; 4] {
    [place.top(), place.right(), place.bottom(), place.left()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;
    use std::time::Duration;

    const FRAME: Duration = Duration::from_millis(16);

    fn place(left: f32, width: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(left), px(0.)), size(px(width), px(30.)))
    }

    fn chosen(key: u64, place: Bounds<Pixels>) -> Option<Chosen> {
        Some(Chosen {
            key,
            place,
            seen_in: place,
        })
    }

    /// The plate resting on the first of two.
    fn resting(now: &mut Instant) -> Way {
        let mut way = Way::new();
        for _ in 0..60 {
            *now += FRAME;
            way.go_on(chosen(1, place(0., 50.)), *now, false);
        }
        assert!(!way.is_moving() && way.last == place(0., 50.));
        way
    }

    #[test]
    fn it_glides_to_the_next_one_and_stretches_on_its_way() {
        let mut now = Instant::now();
        let mut way = resting(&mut now);
        let next = place(100., 80.);
        way.go_on(chosen(2, next), now, false);
        assert_eq!(way.last, place(0., 50.), "it sets out from where it was");
        assert_eq!(way.seen_in, place(0., 180.), "nothing cuts it on its way");
        let mut widest = px(0.);
        for _ in 0..60 {
            now += FRAME;
            way.go_on(chosen(2, next), now, false);
            widest = widest.max(way.last.size.width);
        }
        assert_eq!(way.last, next);
        assert!(!way.is_moving());
        assert!(widest > px(85.), "{widest}: the front edge went ahead");
    }

    #[test]
    fn it_sticks_to_the_chosen_one_when_that_only_moves() {
        let mut now = Instant::now();
        let mut way = resting(&mut now);
        way.go_on(chosen(1, place(-40., 50.)), now + FRAME, false);
        assert_eq!(way.last, place(-40., 50.));
        assert!(!way.is_moving());
    }

    #[test]
    fn a_way_across_the_window_is_not_flown() {
        let mut now = Instant::now();
        let mut way = resting(&mut now);
        way.go_on(chosen(2, place(900., 50.)), now, false);
        assert_eq!(way.last, place(900., 50.));
        assert_eq!(way.shown.get(), 0., "it fades in there");
        assert!(way.left.is_some(), "and out here");
    }

    #[test]
    fn without_motion_it_is_there_at_once() {
        let mut now = Instant::now();
        let mut way = resting(&mut now);
        way.go_on(chosen(2, place(100., 80.)), now, true);
        assert_eq!(way.last, place(100., 80.));
        way.go_on(None, now, true);
        assert!(!way.is_moving() && way.shown.get() == 0.);
    }
}
