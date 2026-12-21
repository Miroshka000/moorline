use super::sea::paint_shape;
use super::{BoatPose, BrandColors, HarborLayout, Sea, Shore};
use crate::motion::rocking;
use gpui::{Bounds, Hsla, PathBuilder, Pixels, Point, SpringState, Window, point, px, size};
use std::time::{Duration, Instant};

/// Longest step of the motion: after a pause the boat goes on, it does not jump.
const LONGEST_STEP: Duration = Duration::from_millis(50);
/// Waves without any wind and how much a full swell adds, in hull lengths.
const RIPPLE: f32 = 0.006;
const SWELL: f32 = 0.02;
/// The swell halves in about this many seconds, and stops being worth a frame below this.
const SWELL_HALF_LIFE: f32 = 1.6;
const SWELL_REST: f32 = 0.02;
/// How fast waves run with a full swell, in radians per second.
const WAVE_SPEED: f32 = 2.6;
/// Thickness of the mooring line and how much it sags, in hull lengths.
const LINE_WIDTH: f32 = 0.009;
const SAG: f32 = 0.2;
/// The line gets this much tighter for every radian the bow swings away.
const SAG_PER_LEAN: f32 = 1.4;
/// The boat counts as calm within this many radians of its rest.
const CALM: f32 = 0.0012;

/// How the boat and the water move at the quay: nudges rock the boat and raise a swell, both die
/// out, and a calm harbor asks for no frames.
#[derive(Debug, Clone, Copy)]
pub struct Harbor {
    lean: SpringState,
    /// Where the lean comes to rest.
    heading: f32,
    swell: f32,
    phase: f32,
    moved_at: Option<Instant>,
}

impl Default for Harbor {
    fn default() -> Self {
        Self {
            lean: SpringState {
                position: 0.,
                velocity: 0.,
            },
            heading: 0.,
            swell: 0.,
            phase: 0.,
            moved_at: None,
        }
    }
}

impl Harbor {
    /// Pushes the boat: `force` in radians per second, to the right when positive.
    pub fn nudge(&mut self, force: f32) {
        self.lean.velocity += force;
        self.swell = (self.swell + force.abs()).min(1.);
    }

    /// The boat comes to rest leaning this much (the wind follows the pointer).
    pub fn head(&mut self, lean: f32) {
        self.heading = lean;
    }

    /// The boat came in with the waves at `phase`, leaning by `lean`: it goes on from there.
    pub fn dock(&mut self, lean: f32, phase: f32, swell: f32) {
        self.lean.position = lean;
        self.phase = phase;
        self.swell = swell;
        self.moved_at = None;
    }

    /// How much the boat leans now, in radians.
    pub fn lean(&self) -> f32 {
        self.lean.position
    }

    /// How far the waves have run, and how high they are, in hull lengths.
    pub fn waves(&self) -> (f32, f32) {
        (self.phase, wave_height(self.swell))
    }

    /// Moves everything on to `now`; `false` once the boat and the water are calm.
    pub fn sail_on(&mut self, now: Instant) -> bool {
        self.step(now);
        let calm = self.is_steady(CALM) && self.swell <= SWELL_REST;
        self.goes_on(!calm)
    }

    /// [`Self::sail_on`] for a boat without water around it, so small that it counts as calm
    /// within `calm` radians.
    pub fn rock_on(&mut self, now: Instant, calm: f32) -> bool {
        self.step(now);
        self.goes_on(!self.is_steady(calm))
    }

    fn is_steady(&self, within: f32) -> bool {
        rocking().is_settled(self.lean, self.heading, within)
    }

    /// Once it is calm the clock stops: the next push starts from rest.
    fn goes_on(&mut self, moving: bool) -> bool {
        if !moving {
            self.moved_at = None;
        }
        moving
    }

    fn step(&mut self, now: Instant) {
        let last = self.moved_at.replace(now).unwrap_or(now);
        let step = now.saturating_duration_since(last).min(LONGEST_STEP);
        let seconds = step.as_secs_f32();
        self.lean = rocking().step(self.lean, self.heading, seconds);
        self.swell *= 0.5_f32.powf(seconds / SWELL_HALF_LIFE);
        self.phase += seconds * WAVE_SPEED * (0.4 + self.swell);
    }

    /// Draws the harbor as it is now.
    pub fn paint(&self, layout: &HarborLayout, colors: &BrandColors, window: &mut Window) {
        let boat = BoatPose {
            tilt: self.lean.position,
            ..layout.boat
        };
        let (phase, wave) = self.waves();
        let sea = Sea {
            left: Shore::straight(0.),
            right: Shore::straight(f32::from(layout.sea.size.width)),
            height: f32::from(layout.sea.size.height),
            boat,
            wave,
            phase,
        };
        sea.paint(colors, window, |window| {
            paint_mooring(&boat, layout.post, colors.fold, window);
        });
    }
}

/// The height of the waves for this much of a swell, in hull lengths.
pub fn wave_height(swell: f32) -> f32 {
    RIPPLE + SWELL * swell
}

/// The mooring line from the bow to `end`, hanging by its own weight; a bow that swings away
/// pulls it tighter.
pub fn paint_mooring(boat: &BoatPose, end: Point<Pixels>, color: Hsla, window: &mut Window) {
    let from = boat.bow();
    let sag = (SAG - boat.tilt * SAG_PER_LEAN).clamp(0.02, SAG * 2.);
    let reach = f32::from((end.x - from.x).abs()) / f32::from(boat.width).max(1.);
    let middle = point(
        (from.x + end.x) / 2.,
        // A line that is hauled in has less of it to sag.
        (from.y + end.y) / 2. + boat.width * (sag * (reach / 0.45).min(1.)),
    );
    let mut path = PathBuilder::stroke((boat.width * LINE_WIDTH).max(px(2.)));
    path.move_to(from);
    path.curve_to(end, middle);
    paint_shape(path.build(), color, window);
}

/// The post on the quay's edge that holds the line: half of it stands over the sea.
pub fn post_bounds(layout: &HarborLayout) -> Bounds<Pixels> {
    let width = (layout.boat.width * 0.045).max(px(12.));
    let extent = size(width, width * 1.7);
    Bounds::centered_at(layout.post, extent)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs the harbor at 60 frames a second until it is calm; how many seconds that took.
    fn seconds_to_calm(harbor: &mut Harbor) -> f32 {
        let start = Instant::now();
        for frame in 0..60 * 60 {
            let at = Duration::from_secs_f32(frame as f32 / 60.);
            if !harbor.sail_on(start + at) {
                return at.as_secs_f32();
            }
        }
        panic!("the harbor never calms down");
    }

    #[test]
    fn a_harbor_nobody_touched_asks_for_no_frames() {
        assert!(!Harbor::default().sail_on(Instant::now()));
    }

    #[test]
    fn a_nudge_rocks_the_boat_for_a_few_seconds() {
        let mut harbor = Harbor::default();
        harbor.nudge(0.5);
        let seconds = seconds_to_calm(&mut harbor);
        assert!((2.0..15.0).contains(&seconds), "{seconds}");
        assert!(harbor.lean.position.abs() < 0.01, "it ends upright");
    }

    #[test]
    fn the_boat_rests_where_the_wind_leaves_it() {
        let mut harbor = Harbor::default();
        harbor.head(0.05);
        seconds_to_calm(&mut harbor);
        assert!((harbor.lean.position - 0.05).abs() < 0.01);
    }
}
