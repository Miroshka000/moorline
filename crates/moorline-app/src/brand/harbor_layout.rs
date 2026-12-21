use super::BoatPose;
use gpui::{Bounds, Pixels, Point, Size, point, px, size};

/// The quay with the form takes this share of the window, within these widths.
const QUAY_SHARE: f32 = 0.44;
const QUAY_WIDTHS: (f32, f32) = (380., 580.);
/// The boat takes these shares of the sea, whichever is smaller.
const BOAT_WIDTH: f32 = 0.56;
const BOAT_HEIGHT: f32 = 0.62;
/// How deep the waterline is, as a share of the window's height.
const WATERLINE: f32 = 0.7;
/// How high above the water the line is made fast on the quay, in hull lengths.
const POST_HEIGHT: f32 = 0.24;

/// Where everything is on the unlock screen: the sea with the boat on the left, the quay with
/// the form on the right, and the post on its edge that holds the mooring line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HarborLayout {
    pub sea: Bounds<Pixels>,
    pub quay_width: Pixels,
    pub boat: BoatPose,
    /// The end of the mooring line, on the edge of the quay.
    pub post: Point<Pixels>,
}

impl HarborLayout {
    /// The harbor of a window of this size.
    pub fn of(window: Size<Pixels>) -> Self {
        let quay = (f32::from(window.width) * QUAY_SHARE).clamp(QUAY_WIDTHS.0, QUAY_WIDTHS.1);
        let sea = size((window.width - px(quay)).max(px(0.)), window.height);
        let by_height = f32::from(sea.height) * BOAT_HEIGHT;
        let hull = by_height.min(f32::from(sea.width) * BOAT_WIDTH);
        let boat = BoatPose {
            center: point(sea.width * 0.46, sea.height * WATERLINE),
            width: px(hull),
            tilt: 0.,
        };
        Self {
            sea: Bounds::new(Point::default(), sea),
            quay_width: px(quay),
            boat,
            post: point(sea.width, boat.center.y - boat.width * POST_HEIGHT),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_boat_floats_inside_the_sea_of_any_window() {
        for (width, height) in [(720., 480.), (1280., 800.), (3840., 2160.)] {
            let window = size(px(width), px(height));
            let harbor = HarborLayout::of(window);
            assert_eq!(harbor.sea.size.width + harbor.quay_width, window.width);
            let (boat, sea) = (harbor.boat, harbor.sea);
            assert!(
                boat.center.x - boat.width / 2. > sea.left(),
                "{width}: the stern"
            );
            assert!(boat.bow().x < sea.right(), "{width}: the bow");
            let height = BoatPose::size_of(boat.width).height;
            assert!(
                boat.center.y - height > sea.top(),
                "{width}: the top of the sail"
            );
            assert!(harbor.post.x == sea.right() && harbor.post.y < boat.center.y);
        }
    }
}
