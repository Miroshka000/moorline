use super::{BoatPose, BrandColors, paint_boat};
use gpui::{IntoElement, Pixels, Styled as _, canvas};

/// The boat as a mark with a hull of `width`, leaning by `tilt` radians.
pub fn boat_mark(width: Pixels, tilt: f32, colors: BrandColors) -> impl IntoElement {
    let size = BoatPose::size_of(width);
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let pose = BoatPose {
                tilt,
                ..BoatPose::inside(bounds)
            };
            paint_boat(&pose, &colors, window);
        },
    )
    .w(size.width)
    .h(size.height)
    .flex_none()
}
