//! How the boat and the mooring lines move; everything else moves by
//! `moorline_ui_panels::look`. gpui skips all of it when the system asks for less motion.

use gpui::{SpringAnimation, SpringConfig, ease_out_quint};
use moorline_ui_panels::look::spring;
use std::time::Duration;

/// The mooring line of a terminal is drawn from top to bottom in this time.
const MOOR: Duration = Duration::from_millis(420);
/// The boat rocks slowly and takes a few swings to calm down.
const ROCK: (f32, f32) = (0.9, 0.22);

/// How much of a terminal's line is drawn this long after its shell came up; `None` once all of
/// it is.
pub fn moored_share(since: Duration) -> Option<f32> {
    let share = since.as_secs_f32() / MOOR.as_secs_f32();
    (share < 1.).then(|| ease_out_quint()(share))
}

/// The boat's lean.
pub fn rock() -> SpringAnimation {
    SpringAnimation::new(rocking()).with_epsilon(0.002)
}

/// The boat's spring itself, for a scene that steps it frame by frame.
pub fn rocking() -> SpringConfig {
    spring(ROCK.0, ROCK.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::SpringState;

    #[test]
    fn a_line_is_drawn_once_and_then_left_alone() {
        assert_eq!(moored_share(Duration::ZERO), Some(0.));
        assert!(moored_share(MOOR / 2).is_some_and(|share| share > 0.5));
        assert_eq!(moored_share(MOOR), None);
    }

    #[test]
    fn the_boat_rocks_a_while() {
        let start = SpringState {
            position: 0.,
            velocity: 0.,
        };
        let seconds = rocking().settle_time(start, 1., 0.01).as_secs_f32();
        assert!((1.0..5.0).contains(&seconds), "{seconds}");
    }
}
