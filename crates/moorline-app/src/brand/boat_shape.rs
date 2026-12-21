//! The outlines of `packaging/icons/moorline-source.png`, on its grid of 1024 units. The
//! straight edges are measured, the front of the sail and the hull are fitted: nothing is more
//! than one unit off.

use super::{BoatPose, BrandColors};
use gpui::{Hsla, Path, PathBuilder, Window};

/// A point of the icon's grid.
type At = (f32, f32);

/// One step of an outline, from the point before it.
enum Step {
    Line(At),
    /// A cubic curve: its two control points and its end.
    Curve(At, At, At),
}

struct Outline {
    start: At,
    steps: &'static [Step],
}

/// The sheet: the curved front edge, the rounded top, the edge the corner is folded along.
const SAIL: Outline = Outline {
    start: (211., 734.5),
    steps: &[
        Step::Curve((359.1, 566.6), (453.6, 356.2), (490., 136.)),
        Step::Curve((491.5, 121.5), (501., 111.5), (514., 111.5)),
        Step::Curve((524., 111.5), (532., 116.5), (538.5, 126.)),
        Step::Line((804.5, 398.)),
        Step::Curve((807.5, 401.), (809., 405.), (809., 409.)),
        Step::Line((809., 711.5)),
        Step::Curve((809., 724.2), (798.7, 734.5), (786., 734.5)),
    ],
};

/// The folded corner of the sheet, over it.
const FOLD: Outline = Outline {
    start: (538.5, 126.),
    steps: &[
        Step::Line((804.5, 398.)),
        Step::Line((596., 398.)),
        Step::Curve((576., 398.), (560.5, 383.), (558.8, 364.)),
    ],
};

const HULL: Outline = Outline {
    start: (132.5, 777.5),
    steps: &[
        Step::Curve((234.9, 895.4), (358.5, 914.4), (511.7, 915.5)),
        Step::Curve((664.9, 914.4), (788.5, 895.4), (890.9, 777.5)),
    ],
};

/// The hull's width and the whole boat's height on the grid.
pub(super) const HULL_WIDTH: f32 = 758.4;
pub(super) const BOAT_HEIGHT: f32 = 804.;
/// The boat leans around the middle of its waterline.
pub(super) const PIVOT: At = (511.7, 800.);
/// The top of the sail, for fitting the boat into a box.
pub(super) const TOP: f32 = 111.5;
/// Where the mooring line is made fast: just inside the bow.
pub(super) const BOW: At = (868., 789.);

/// Draws the boat in `pose`.
pub fn paint_boat(pose: &BoatPose, colors: &BrandColors, window: &mut Window) {
    for (outline, color) in [
        (&SAIL, colors.sail),
        (&FOLD, colors.fold),
        (&HULL, colors.hull),
    ] {
        paint_outline(outline, pose, color, window);
    }
}

fn paint_outline(outline: &Outline, pose: &BoatPose, color: Hsla, window: &mut Window) {
    match outline_path(outline, pose) {
        Ok(path) => window.paint_path(path, color),
        // Only a pose with a NaN in it cannot be drawn; the next frame brings another.
        Err(error) => tracing::debug!(%error, "the boat was not drawn"),
    }
}

fn outline_path(outline: &Outline, pose: &BoatPose) -> anyhow::Result<Path> {
    let mut path = PathBuilder::fill();
    path.move_to(pose.place(outline.start));
    for step in outline.steps {
        match *step {
            Step::Line(to) => path.line_to(pose.place(to)),
            Step::Curve(from, before, to) => {
                path.cubic_bezier_to(pose.place(to), pose.place(from), pose.place(before));
            }
        }
    }
    path.close();
    path.build()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, px};

    #[test]
    fn every_outline_makes_a_path() {
        let pose = BoatPose {
            center: point(px(100.), px(100.)),
            width: px(22.),
            tilt: 0.1,
        };
        for outline in [&SAIL, &FOLD, &HULL] {
            assert!(outline_path(outline, &pose).is_ok());
        }
    }
}
