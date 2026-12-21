use super::motion::{APPEAR, slow_down};
use std::time::Instant;

/// Something that is gone already and is only drawn on its way out: it takes no clicks, and whoever
/// keeps it drops it once nothing of it shows.
#[derive(Debug, Clone)]
pub struct Leaving<T> {
    pub what: T,
    since: Instant,
}

impl<T> Leaving<T> {
    /// `what` left at `now`.
    pub fn new(what: T, now: Instant) -> Self {
        Self { what, since: now }
    }

    /// How much of it still shows at `now`, from 1 to 0.
    pub fn shown(&self, now: Instant) -> f32 {
        let elapsed = now.saturating_duration_since(self.since);
        1. - slow_down(elapsed.as_secs_f32() / APPEAR.as_secs_f32())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_shows_less_and_less_until_it_is_gone() {
        let now = Instant::now();
        let leaving = Leaving::new("a card", now);
        assert_eq!(leaving.shown(now), 1.);
        assert!((0.0..0.5).contains(&leaving.shown(now + APPEAR / 2)));
        assert_eq!(leaving.shown(now + APPEAR), 0.);
    }
}
