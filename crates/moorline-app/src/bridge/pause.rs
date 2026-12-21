use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::watch;

/// `base` plus up to a quarter more, so windows started together do not retry in step.
pub fn jittered(base: Duration) -> Duration {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.subsec_nanos())
        .unwrap_or_default();
    base + base.mul_f64(f64::from(nanos % 1000) / 4000.)
}

/// Sleeps for `pause`; `false` when the window closes first.
pub async fn sleep_unless_closing(pause: Duration, closing: &mut watch::Receiver<bool>) -> bool {
    tokio::select! {
        () = tokio::time::sleep(pause) => true,
        _ = closing.wait_for(|closed| *closed) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jitter_stays_within_a_quarter() {
        let base = Duration::from_secs(4);
        let pause = jittered(base);
        assert!(
            pause >= base && pause <= base + Duration::from_secs(1),
            "{pause:?}"
        );
    }
}
