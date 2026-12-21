use std::time::{Duration, Instant};

/// How long a request still waits for an answer.
#[derive(Debug, Clone, Copy)]
pub struct AnswerClock {
    arrived: Instant,
    lifetime: Duration,
}

impl AnswerClock {
    /// A request that came at `arrived` and waits for `lifetime`.
    pub fn new(arrived: Instant, lifetime: Duration) -> Self {
        Self { arrived, lifetime }
    }

    /// How long it has waited at `now`.
    pub fn age(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.arrived)
    }

    /// The time left for an answer at `now`.
    pub fn left(&self, now: Instant) -> Duration {
        self.lifetime.saturating_sub(self.age(now))
    }

    /// The share of the time for an answer that is left at `now`, from 1 to 0.
    pub fn share_left(&self, now: Instant) -> f32 {
        (self.left(now).as_secs_f32() * self.pace()).clamp(0., 1.)
    }

    /// The share that runs out in a second.
    pub fn pace(&self) -> f32 {
        1. / self.lifetime.as_secs_f32().max(f32::EPSILON)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_for_an_answer_runs_out() {
        let start = Instant::now();
        let clock = AnswerClock::new(start, Duration::from_secs(45));
        assert_eq!(clock.share_left(start), 1.);
        assert_eq!(clock.left(start).as_secs(), 45);
        assert!((clock.pace() * 45. - 1.).abs() < 0.001);
        let half = start + Duration::from_millis(22_500);
        assert!((clock.share_left(half) - 0.5).abs() < 0.001);
        let late = start + Duration::from_secs(60);
        assert_eq!(clock.share_left(late), 0.);
        assert!(clock.left(late).is_zero());
    }

    #[test]
    fn a_request_that_is_already_over_has_no_time() {
        let now = Instant::now();
        let clock = AnswerClock::new(now, Duration::ZERO);
        assert_eq!(clock.share_left(now), 0.);
    }
}
