use gpui::{SpringConfig, SpringState};
use std::time::Instant;

/// A number that follows its target on a spring, stepped by whoever paints it. It keeps its speed
/// when the target changes on the way, so nothing ever jerks.
#[derive(Debug, Clone, Copy)]
pub struct SpringValue {
    state: SpringState,
    target: f32,
    /// This close to the target it counts as arrived.
    close: f32,
    /// The spring it follows now and the last step; `None` while it rests.
    course: Option<(SpringConfig, Instant)>,
}

impl SpringValue {
    /// A share, a warmth, an opacity: 0 to 1.
    pub fn share(at: f32) -> Self {
        Self::resting(at, 0.004)
    }

    /// A place or a length in pixels.
    pub fn pixels(at: f32) -> Self {
        Self::resting(at, 0.15)
    }

    fn resting(at: f32, close: f32) -> Self {
        Self {
            state: SpringState {
                position: at,
                velocity: 0.,
            },
            target: at,
            close,
            course: None,
        }
    }

    /// Goes on to `now` on its way, and heads for `target` on `spring` from there.
    pub fn follow(&mut self, target: f32, spring: SpringConfig, now: Instant) {
        self.go_on(now);
        self.target = target;
        self.course = (!spring.is_settled(self.state, target, self.close)).then_some((spring, now));
        if self.course.is_none() {
            self.jump(target);
        }
    }

    /// Is at `to` at once and rests.
    pub fn jump(&mut self, to: f32) {
        *self = Self::resting(to, self.close);
    }

    /// Is at `at` now and still as fast as it was: what it is measured from has moved.
    pub fn carry_to(&mut self, at: f32, now: Instant) {
        self.go_on(now);
        self.state.position = at;
        self.course = self.course.map(|(spring, _)| (spring, now));
    }

    /// Where it is.
    pub fn get(&self) -> f32 {
        self.state.position
    }

    /// Where it is, never past 0 or 1.
    pub fn clamped(&self) -> f32 {
        self.state.position.clamp(0., 1.)
    }

    /// Whether another frame would show it somewhere else.
    pub fn is_moving(&self) -> bool {
        self.course.is_some()
    }

    fn go_on(&mut self, now: Instant) {
        if let Some((spring, last)) = self.course {
            let step = now.saturating_duration_since(last).as_secs_f32();
            self.state = spring.step(self.state, self.target, step);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::motion::spring;
    use super::*;
    use std::time::Duration;

    const FRAME: Duration = Duration::from_millis(16);

    #[test]
    fn it_arrives_and_then_asks_for_no_frames() {
        let mut value = SpringValue::share(0.);
        let mut now = Instant::now();
        value.follow(1., spring(0.3, 1.), now);
        assert!(value.is_moving() && value.get() == 0.);
        for _ in 0..60 {
            now += FRAME;
            value.follow(1., spring(0.3, 1.), now);
        }
        assert!(!value.is_moving());
        assert_eq!(value.get(), 1.);
    }

    #[test]
    fn a_long_rest_is_not_a_long_step() {
        let mut value = SpringValue::share(0.);
        let start = Instant::now();
        value.follow(0., spring(0.3, 1.), start);
        let later = start + Duration::from_secs(60);
        value.follow(1., spring(0.3, 1.), later);
        assert_eq!(value.get(), 0., "it sets out only now");
    }

    #[test]
    fn a_new_target_on_the_way_keeps_the_speed() {
        let mut value = SpringValue::pixels(0.);
        let start = Instant::now();
        value.follow(100., spring(0.4, 1.), start);
        value.follow(100., spring(0.4, 1.), start + FRAME * 4);
        let before = value.get();
        value.follow(-100., spring(0.4, 1.), start + FRAME * 4);
        value.follow(-100., spring(0.4, 1.), start + FRAME * 4 + FRAME / 8);
        assert!(value.get() > before, "it still coasts the old way first");
    }
}
