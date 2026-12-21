//! Delays between reconnect attempts.

use crate::options::ReconnectPolicy;
use std::time::Duration;

/// Doublings before the delay stops growing anyway (keeps the arithmetic small).
const MAX_DOUBLINGS: u32 = 16;

/// The wait before attempt `attempt` (1-based): doubling from the first delay up to the cap,
/// then "equal jitter": half fixed, half random. The capped attempts are jittered too, so
/// clients that lost the same server do not come back in step.
pub(crate) fn delay(policy: ReconnectPolicy, attempt: u32) -> Duration {
    let doublings = attempt.saturating_sub(1).min(MAX_DOUBLINGS);
    let base = policy
        .first_delay
        .saturating_mul(1 << doublings)
        .min(policy.max_delay);
    let half = base / 2;
    half + half.mul_f64(rand::random::<f64>())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> ReconnectPolicy {
        ReconnectPolicy {
            first_delay: Duration::from_secs(1),
            max_delay: Duration::from_secs(30),
        }
    }

    #[test]
    fn delays_double_within_their_jitter_band_and_stop_at_the_cap() {
        for (attempt, base) in [
            (1, 1),
            (2, 2),
            (3, 4),
            (5, 16),
            (6, 30),
            (40, 30),
            (u32::MAX, 30),
        ] {
            let base = Duration::from_secs(base);
            for _ in 0..20 {
                let wait = delay(policy(), attempt);
                assert!(
                    wait >= base / 2 && wait <= base,
                    "attempt {attempt}: {wait:?}"
                );
            }
        }
    }

    #[test]
    fn capped_delays_are_still_jittered() {
        let waits: std::collections::HashSet<Duration> =
            (0..50).map(|_| delay(policy(), 100)).collect();
        assert!(waits.len() > 1, "the capped delay never varies");
    }
}
