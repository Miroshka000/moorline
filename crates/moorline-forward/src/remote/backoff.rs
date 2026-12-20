use std::time::Duration;

const FIRST_DELAY: Duration = Duration::from_secs(1);
const MAX_DELAY: Duration = Duration::from_secs(60);
/// Every delay, the capped ones too, is spread by up to this share either way, so forwards
/// waiting on the same server do not retry in step.
const JITTER: f64 = 0.2;

/// Delays between attempts to listen on the server again: doubling up to [`MAX_DELAY`].
#[derive(Debug)]
pub(super) struct Backoff {
    next: Duration,
}

impl Backoff {
    pub(super) fn new() -> Self {
        Self { next: FIRST_DELAY }
    }

    pub(super) fn reset(&mut self) {
        self.next = FIRST_DELAY;
    }

    pub(super) fn next_delay(&mut self) -> Duration {
        let base = self.next;
        self.next = (base * 2).min(MAX_DELAY);
        base.mul_f64(rand::random_range(1.0 - JITTER..=1.0 + JITTER))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn within_jitter(delay: Duration, base: Duration) -> bool {
        delay >= base.mul_f64(1.0 - JITTER) && delay <= base.mul_f64(1.0 + JITTER)
    }

    #[test]
    fn delays_double_up_to_the_cap_with_jitter_on_every_attempt() {
        let mut backoff = Backoff::new();
        let mut base = FIRST_DELAY;
        for _ in 0..12 {
            let delay = backoff.next_delay();
            assert!(within_jitter(delay, base), "{delay:?} around {base:?}");
            base = (base * 2).min(MAX_DELAY);
        }
        let capped: Vec<Duration> = (0..20).map(|_| backoff.next_delay()).collect();
        assert!(capped.iter().all(|d| within_jitter(*d, MAX_DELAY)));
        assert!(
            capped.iter().any(|d| *d != capped[0]),
            "capped delays still vary"
        );
    }

    #[test]
    fn reset_starts_over() {
        let mut backoff = Backoff::new();
        for _ in 0..5 {
            backoff.next_delay();
        }
        backoff.reset();
        assert!(within_jitter(backoff.next_delay(), FIRST_DELAY));
    }
}
