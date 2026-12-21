use super::{QUAY_GONE, Voyage};
use crate::brand::Harbor;
use gpui::{Pixels, Size, px};
use std::time::{Duration, Instant};

/// How long the boat takes out of the harbor, and home.
const OUT: Duration = Duration::from_millis(1100);
const HOME: Duration = Duration::from_millis(1000);
/// The sea has left the window's corner, where the small boat is, after this share.
const CORNER_FREE: f32 = 0.36;
/// Left edge and hull length of the boat on the connect plate.
pub const PLATE_BOAT_LEFT: Pixels = px(15.);
pub const PLATE_BOAT_WIDTH: Pixels = px(22.);
/// Room for the window buttons macOS draws in this corner.
pub const TRAFFIC_LIGHTS: Pixels = if cfg!(target_os = "macos") {
    px(64.)
} else {
    px(0.)
};

/// Which way the boat goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Course {
    /// The vault opened: the boat sails out and the workspace appears behind it.
    Out,
    /// The vault is locked: the boat comes in and moors.
    Home,
}

/// The way of the boat between the unlock screen and the workspace.
#[derive(Debug, Clone, Copy)]
pub struct Crossing {
    pub course: Course,
    /// The first frame of it; before that it has not set out, however long that frame takes.
    started: Option<Instant>,
    /// How the boat lay at the quay when it set out.
    harbor: Harbor,
}

impl Crossing {
    /// Sets out with the next frame; `harbor` is how the boat lies at the quay.
    pub fn new(course: Course, harbor: Harbor) -> Self {
        Self {
            course,
            started: None,
            harbor,
        }
    }

    /// How much of the way is done at `now`, from 0 to 1; `None` when the boat has arrived.
    pub fn go_on(&mut self, now: Instant) -> Option<f32> {
        let started = *self.started.get_or_insert(now);
        let length = match self.course {
            Course::Out => OUT,
            Course::Home => HOME,
        };
        let elapsed = now.saturating_duration_since(started);
        let share = elapsed.as_secs_f32() / length.as_secs_f32();
        (share < 1.).then_some(share)
    }

    /// The sea at `share` of the way.
    pub fn voyage(&self, share: f32, window: Size<Pixels>) -> Voyage {
        match self.course {
            Course::Out => Voyage::out(share, window, &self.harbor),
            Course::Home => Voyage::home(share, window),
        }
    }

    /// Whether anything of the quay can still be seen at `share` of the way.
    pub fn shows_quay(&self, share: f32) -> bool {
        self.course == Course::Home || share < QUAY_GONE
    }

    /// Whether the wave has just passed the small boat in the corner.
    pub fn frees_corner(&self, share: f32) -> bool {
        self.course == Course::Out && share >= CORNER_FREE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_boat_sets_out_and_arrives() {
        let start = Instant::now();
        for (course, length) in [(Course::Out, OUT), (Course::Home, HOME)] {
            let mut crossing = Crossing::new(course, Harbor::default());
            assert_eq!(crossing.go_on(start), Some(0.), "it starts with a frame");
            assert!(crossing.go_on(start + length / 2).is_some());
            assert_eq!(crossing.go_on(start + length), None);
        }
    }
}
