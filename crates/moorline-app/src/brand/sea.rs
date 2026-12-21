use super::{BoatPose, BrandColors, paint_boat};
use gpui::{Hsla, Path, PathBuilder, Pixels, Window, point, px};
use std::f32::consts::TAU;

/// Length of a wave, in hull lengths, and the distance between the points it is drawn through.
const WAVE_LENGTH: f32 = 0.55;
const STEP: f32 = 12.;
/// How much deeper the water stands on the hull than its waterline, in hull lengths.
const DRAUGHT: f32 = 0.055;
/// How often a shore swings from the top of the window to its bottom.
const SHORE_WAVES: f32 = 0.85;

/// An upright edge of the sea. At rest it is straight; while the sea runs in or out it is a wave
/// itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shore {
    pub x: f32,
    /// How far it swings to both sides, and where in its swing it is.
    pub swing: f32,
    pub phase: f32,
}

impl Shore {
    /// A straight edge at `x`.
    pub fn straight(x: f32) -> Self {
        Self {
            x,
            swing: 0.,
            phase: 0.,
        }
    }

    /// Where it is at this height of a window `height` high.
    fn at(&self, y: f32, height: f32) -> f32 {
        let turn = y / height.max(1.) * TAU * SHORE_WAVES + self.phase;
        // A second, shorter wave keeps it from looking like a drawn sine.
        self.x + self.swing * (turn.sin() + 0.35 * (turn * 2.3 - self.phase * 0.6).sin())
    }
}

/// The sea between two shores, and the boat in it, at one moment.
#[derive(Debug, Clone, Copy)]
pub struct Sea {
    pub left: Shore,
    pub right: Shore,
    pub height: f32,
    pub boat: BoatPose,
    /// Height of the waves in hull lengths, and how far they have run.
    pub wave: f32,
    pub phase: f32,
}

impl Sea {
    /// Draws the sea and the boat; `behind` draws what is between the sky and the boat.
    pub fn paint(
        &self,
        colors: &BrandColors,
        window: &mut Window,
        behind: impl FnOnce(&mut Window),
    ) {
        paint_shape(self.sky(), colors.plate, window);
        behind(window);
        paint_boat(&self.boat, colors, window);
        if let Some(water) = self.water() {
            paint_shape(water, colors.water, window);
        }
    }

    /// Everything between the shores; the water is drawn over it.
    fn sky(&self) -> anyhow::Result<Path> {
        let mut path = PathBuilder::fill();
        path.move_to(at(self.left.at(0., self.height), 0.));
        self.along(&mut path, &self.left, 0., self.height);
        self.along(&mut path, &self.right, self.height, 0.);
        path.close();
        path.build()
    }

    /// The water up to its waves; `None` where the shores have met.
    fn water(&self) -> Option<anyhow::Result<Path>> {
        let hull = f32::from(self.boat.width);
        let calm = f32::from(self.boat.center.y) + hull * DRAUGHT;
        let from = self.left.at(calm, self.height);
        let to = self.right.at(calm, self.height);
        if from >= to {
            return None;
        }
        let top = |x: f32| {
            let turn = TAU * x / (hull * WAVE_LENGTH) - self.phase;
            let height = turn.sin() + 0.35 * (turn * 2.3 + self.phase * 0.7).sin();
            calm + height * hull * self.wave
        };
        let mut path = PathBuilder::fill();
        path.move_to(at(from, top(from)));
        let mut x = from;
        while x < to {
            x = (x + STEP).min(to);
            path.line_to(at(x, top(x)));
        }
        self.along(&mut path, &self.right, calm, self.height);
        self.along(&mut path, &self.left, self.height, calm);
        path.close();
        Some(path.build())
    }

    /// Goes along `shore` from one height to another.
    fn along(&self, path: &mut PathBuilder, shore: &Shore, from: f32, to: f32) {
        let steps = if shore.swing == 0. {
            1
        } else {
            (((to - from).abs() / STEP).ceil() as usize).max(1)
        };
        for step in 0..=steps {
            let y = from + (to - from) * step as f32 / steps as f32;
            path.line_to(at(shore.at(y, self.height), y));
        }
    }
}

fn at(x: f32, y: f32) -> gpui::Point<Pixels> {
    point(px(x), px(y))
}

pub(super) fn paint_shape(shape: anyhow::Result<Path>, color: Hsla, window: &mut Window) {
    match shape {
        Ok(shape) => window.paint_path(shape, color),
        // Only a point that is not a number cannot be drawn; the next frame brings another.
        Err(error) => tracing::debug!(%error, "a part of the sea was not drawn"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brand::HarborLayout;
    use gpui::size;

    fn sea(left: f32, right: f32) -> Sea {
        let layout = HarborLayout::of(size(px(900.), px(600.)));
        let swinging = |x| Shore {
            x,
            swing: 20.,
            phase: 1.,
        };
        Sea {
            left: swinging(left),
            right: swinging(right),
            height: 600.,
            boat: layout.boat,
            wave: 0.01,
            phase: 1.,
        }
    }

    #[test]
    fn the_sea_has_a_shape_wherever_its_shores_are() {
        for (left, right) in [(0., 500.), (-40., 940.), (300., 940.)] {
            let sea = sea(left, right);
            assert!(sea.sky().is_ok());
            assert!(sea.water().is_some_and(|water| water.is_ok()));
        }
        assert!(sea(500., 400.).water().is_none(), "the shores have met");
    }

    #[test]
    fn a_shore_at_rest_is_straight() {
        let shore = Shore::straight(40.);
        assert_eq!((shore.at(0., 600.), shore.at(333., 600.)), (40., 40.));
    }
}
