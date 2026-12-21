//! Movement that takes minutes. gpui can move a painted picture in the scene it already has, so
//! nothing is laid out or painted for its frames: they stay even whatever else the window does,
//! and cost next to nothing.

use gpui::{App, Global, Pixels, Point, TimedTransformation, Transformation, point};
use std::time::{Duration, Instant};

/// Enough for the eye, also on screens that show more.
pub(super) const PICTURE_FPS: f32 = 60.;
/// A picture is painted anew before its way has taken this long.
const LEAST_WAY: Duration = Duration::from_secs(2);

/// When gpui's clock of moving pictures began. gpui keeps it to itself: this is taken as the app
/// starts, a few milliseconds later, and so far ahead of its place is a picture.
struct SceneClock(Instant);

impl Global for SceneClock {}

/// Call it as early as possible.
pub(crate) fn start_scene_clock(cx: &mut App) {
    let now = cx.background_executor().now();
    cx.set_global(SceneClock(now));
}

/// The way of a picture that is moved by `from` now and goes on by `speed` pixels a second.
/// `None` where it has to be painted frame by frame: right after the start of the app, and when
/// the system asks for less motion.
pub fn at_even_pace(
    from: Point<Pixels>,
    speed: Point<f32>,
    cx: &App,
) -> Option<TimedTransformation> {
    let clock = cx.try_global::<SceneClock>()?;
    let now = cx.background_executor().now();
    // gpui goes the same way over and over, and all ways began with its clock. One that takes as
    // long as the clock has run begins now, and has its end as far ahead.
    let period = now.saturating_duration_since(clock.0);
    if cx.reduce_motion() || period < LEAST_WAY {
        return None;
    }
    let way = speed.map(|speed| gpui::px(speed * period.as_secs_f32()));
    let to = point(from.x + way.x, from.y + way.y);
    let way = TimedTransformation::new(period)
        .from(Transformation::translate(from))
        .to(Transformation::translate(to))
        .with_max_fps(PICTURE_FPS);
    Some(way)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, px};

    fn way(cx: &App) -> Option<TimedTransformation> {
        at_even_pace(point(px(7.), px(0.)), point(-20., 0.), cx)
    }

    #[gpui::test]
    fn a_way_is_as_long_as_the_clock_has_run(cx: &mut TestAppContext) {
        cx.update(|cx| {
            assert!(way(cx).is_none(), "there is no clock yet");
            start_scene_clock(cx);
            assert!(way(cx).is_none(), "the way would be over at once");
        });
        cx.executor().advance_clock(Duration::from_secs(50));
        cx.update(|cx| {
            let expected = TimedTransformation::new(Duration::from_secs(50))
                .from(Transformation::translate(point(px(7.), px(0.))))
                .to(Transformation::translate(point(px(-993.), px(0.))))
                .with_max_fps(PICTURE_FPS);
            assert_eq!(way(cx), Some(expected));
            cx.set_reduce_motion(true);
            assert!(way(cx).is_none(), "nothing moves by itself");
        });
    }
}
