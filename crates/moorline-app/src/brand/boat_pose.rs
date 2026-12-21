use super::boat_shape::{BOAT_HEIGHT, BOW, HULL_WIDTH, PIVOT, TOP};
use gpui::{Bounds, Pixels, Point, Size, point, px, size};

/// Where the boat is, how big, and how it leans.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoatPose {
    /// The middle of the waterline, which the boat leans around.
    pub center: Point<Pixels>,
    /// Length of the hull.
    pub width: Pixels,
    /// Lean, in radians; positive leans to the right.
    pub tilt: f32,
}

impl BoatPose {
    /// The boat upright inside `bounds`, as large as fits.
    pub fn inside(bounds: Bounds<Pixels>) -> Self {
        let by_height = f32::from(bounds.size.height) / BOAT_HEIGHT;
        let scale = by_height.min(f32::from(bounds.size.width) / HULL_WIDTH);
        let spare = f32::from(bounds.size.height) - BOAT_HEIGHT * scale;
        let waterline = (PIVOT.1 - TOP) * scale + spare / 2.;
        Self {
            center: point(bounds.center().x, bounds.top() + px(waterline)),
            width: px(HULL_WIDTH * scale),
            tilt: 0.,
        }
    }

    /// The box an upright boat of this hull length takes.
    pub fn size_of(width: Pixels) -> Size<Pixels> {
        size(width, width * (BOAT_HEIGHT / HULL_WIDTH))
    }

    /// Where the mooring line is made fast.
    pub fn bow(&self) -> Point<Pixels> {
        self.place(BOW)
    }

    /// A point of the icon's grid in the window.
    pub(super) fn place(&self, (x, y): (f32, f32)) -> Point<Pixels> {
        let scale = f32::from(self.width) / HULL_WIDTH;
        let (x, y) = ((x - PIVOT.0) * scale, (y - PIVOT.1) * scale);
        let (sin, cos) = self.tilt.sin_cos();
        self.center + point(px(x * cos - y * sin), px(x * sin + y * cos))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(one: Pixels, other: f32) -> bool {
        (f32::from(one) - other).abs() < 0.01
    }

    #[test]
    fn the_boat_fills_the_box_made_for_it() {
        let bounds = Bounds::new(point(px(10.), px(20.)), BoatPose::size_of(px(200.)));
        let pose = BoatPose::inside(bounds);
        assert!(close(pose.width, 200.));
        assert!(close(pose.place((PIVOT.0, TOP)).y, 20.), "the top touches");
        let keel = pose.place((PIVOT.0, TOP + BOAT_HEIGHT));
        assert!(
            close(keel.y, f32::from(bounds.bottom())),
            "the keel touches"
        );
    }

    #[test]
    fn leaning_turns_around_the_waterline() {
        let mut pose = BoatPose::inside(Bounds::new(Point::default(), BoatPose::size_of(px(100.))));
        let upright = pose.bow();
        pose.tilt = 0.2;
        assert_eq!(pose.place(PIVOT), pose.center);
        assert!(pose.bow().y > upright.y, "leaning right dips the bow");
    }
}
