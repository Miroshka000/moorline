//! How things move, shared by the panels and the app so the window moves as one. Everything
//! starts softly and stops softly: what follows a click hangs on a spring, what appears slows
//! down as it arrives. gpui skips all of it when the system asks for less motion.

use gpui::{Animation, SpringAnimation, SpringConfig};
use std::time::Duration;

/// Something appears or gives way to something else.
pub const APPEAR: Duration = Duration::from_millis(280);
/// How long the way of an edge feels, in seconds, and how little it overshoots.
const GLIDE: (f32, f32) = (0.42, 0.96);
/// The edge of a gliding plate that goes ahead: quicker, so the plate stretches on its way.
const LEAD: (f32, f32) = (0.34, 0.96);
/// Warming up under the pointer must feel immediate, cooling down may take its time.
const WARM_UP: (f32, f32) = (0.16, 1.);
const COOL_DOWN: (f32, f32) = (0.46, 1.);
/// Being pressed in, and coming back with a little swing.
const PRESS: (f32, f32) = (0.12, 1.);
const RELEASE: (f32, f32) = (0.34, 0.62);

/// Once: it slows down as it arrives.
pub fn appear() -> Animation {
    Animation::new(APPEAR).with_easing(slow_down)
}

/// Quick to start, soft to stop; 0 to 1.
pub fn slow_down(share: f32) -> f32 {
    1. - (1. - share.clamp(0., 1.)).powi(3)
}

/// Soft at both ends; 0 to 1.
pub fn ease_both(share: f32) -> f32 {
    let share = share.clamp(0., 1.);
    share * share * (3. - 2. * share)
}

/// Widths, heights and positions that follow a click.
pub fn glide() -> SpringAnimation {
    SpringAnimation::new(gliding()).with_epsilon(0.2)
}

/// The spring of [`glide`], for what is stepped frame by frame.
pub(super) fn gliding() -> SpringConfig {
    spring(GLIDE.0, GLIDE.1)
}

pub(super) fn leading() -> SpringConfig {
    spring(LEAD.0, LEAD.1)
}

/// Follows the pointer: up to 1 quickly, down to 0 slowly.
pub(super) fn warming(up: bool) -> SpringConfig {
    let (period, damping) = if up { WARM_UP } else { COOL_DOWN };
    spring(period, damping)
}

/// Follows the mouse button.
pub(super) fn pressing(down: bool) -> SpringConfig {
    let (period, damping) = if down { PRESS } else { RELEASE };
    spring(period, damping)
}

/// Colors and opacities (0 to 1) that follow a state.
pub fn fade() -> SpringAnimation {
    SpringAnimation::new(spring(GLIDE.0, 1.)).with_epsilon(0.004)
}

/// A spring that would swing with `period` seconds and dies out by `damping` (1: no overshoot).
pub fn spring(period: f32, damping: f32) -> SpringConfig {
    let frequency = std::f32::consts::TAU / period;
    SpringConfig::new(frequency * frequency, 2. * damping * frequency, 1.)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::SpringState;

    fn seconds(spring: SpringConfig) -> f32 {
        let start = SpringState {
            position: 0.,
            velocity: 0.,
        };
        spring.settle_time(start, 1., 0.02).as_secs_f32()
    }

    #[test]
    fn nothing_gets_in_the_way_for_long() {
        assert!(seconds(gliding()) < 0.5, "{}", seconds(gliding()));
        assert!(seconds(leading()) < seconds(gliding()));
        assert!(seconds(warming(true)) < 0.2, "the pointer is answered now");
        assert!(seconds(warming(false)) > seconds(warming(true)));
    }

    #[test]
    fn easings_go_from_nothing_to_all_without_turning_back() {
        for ease in [slow_down as fn(f32) -> f32, ease_both] {
            let shares: Vec<f32> = (0..=50).map(|step| ease(step as f32 / 50.)).collect();
            assert!(shares.is_sorted(), "{shares:?}");
            assert_eq!((shares[0], shares[50]), (0., 1.));
        }
    }
}
