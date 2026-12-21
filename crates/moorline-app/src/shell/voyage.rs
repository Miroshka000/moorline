use crate::brand::{
    BoatPose, BrandColors, Harbor, HarborLayout, Sea, Shore, paint_mooring, post_bounds,
    wave_height,
};
use gpui::{Bounds, Pixels, Point, Size, Window, fill, point, px};
use gpui_component::Theme;
use moorline_ui_panels::look::{ease_both, slow_down};
use std::f32::consts::{PI, TAU};

/// The quay is gone under the sea after this share of the way out.
pub(super) const QUAY_GONE: f32 = 0.5;
/// How much the shores swing while the sea moves, as a share of the window's width.
const SWING: f32 = 0.018;
/// The waves on the way, as a swell (1 is the highest).
const SWELL: f32 = 0.55;
/// How far the waves and the shores run on the whole way, in radians.
const WAVES_RUN: f32 = 7.;
/// How far the boat leans into its way, in radians, and how high it rides, in hull lengths.
const LEAN: f32 = 0.09;
const RIDE: f32 = 0.014;
/// How far outside of the window the boat's middle has to be to be gone, in hull lengths.
const GONE: f32 = 0.64;

/// What the sea looks like at one moment of the boat's way out or home.
#[derive(Debug, Clone, Copy)]
pub struct Voyage {
    sea: Sea,
    /// The free end of the mooring line and how much of the line shows.
    line: Option<(Point<Pixels>, f32)>,
    /// The post on the quay the line is made fast to, and how much of it shows.
    post: (Bounds<Pixels>, f32),
}

impl Voyage {
    /// The vault opened. The boat casts off and sails out to the right; the sea first runs over
    /// the quay, then follows the boat and leaves the workspace behind. `harbor` is how the boat
    /// lay at the quay; `share` goes from 0 to 1.
    pub fn out(share: f32, window: Size<Pixels>, harbor: &Harbor) -> Self {
        let layout = HarborLayout::of(window);
        let (width, height) = (f32::from(window.width), f32::from(window.height));
        let swing = width * SWING;
        let hull = f32::from(layout.boat.width);
        let (phase, wave) = harbor.waves();
        let run = share * WAVES_RUN;
        let flood = ease_both(share / 0.45);
        let right = Shore {
            x: mix(f32::from(layout.sea.size.width), width + swing * 1.5, flood),
            swing: swing * (flood * PI).sin(),
            phase: run,
        };
        let left = Shore {
            x: mix(
                -swing * 1.5,
                width + swing * 1.5,
                ease_both((share - 0.24) / 0.76),
            ),
            swing,
            phase: 2. - run,
        };
        let sailed = ease_both((share - 0.05) / 0.87).powf(1.25);
        let x = mix(f32::from(layout.boat.center.x), width + hull * GONE, sailed);
        let settled = ease_both(share / 0.25);
        let lean = LEAN * (share.powf(0.8) * PI).sin();
        let boat = BoatPose {
            center: point(px(x), ride(&layout, share)),
            tilt: mix(harbor.lean(), lean, settled),
            ..layout.boat
        };
        let cast_off = ease_both(share / 0.22);
        let end = mix_points(layout.post, boat.bow(), cast_off);
        Self {
            sea: Sea {
                left,
                right,
                height,
                boat,
                wave: mix(wave, wave_height(SWELL), settled),
                phase: phase + run,
            },
            line: (cast_off < 1.).then_some((end, 1. - cast_off)),
            post: (post_bounds(&layout), 1. - cast_off),
        }
    }

    /// The vault is locked, or the window opens on a locked one. The sea runs in up to the quay,
    /// the boat comes with it, slows down and throws its line.
    pub fn home(share: f32, window: Size<Pixels>) -> Self {
        let layout = HarborLayout::of(window);
        let (width, height) = (f32::from(window.width), f32::from(window.height));
        let swing = width * SWING;
        let hull = f32::from(layout.boat.width);
        let flood = slow_down(share / 0.62);
        let right = Shore {
            x: mix(-swing * 1.5, f32::from(layout.sea.size.width), flood),
            swing: swing * (1. - flood),
            phase: share * WAVES_RUN,
        };
        let sailed = slow_down((share - 0.06) / 0.94);
        let x = mix(-hull * GONE, f32::from(layout.boat.center.x), sailed);
        let boat = BoatPose {
            center: point(px(x), ride(&layout, share)),
            tilt: HOME_LEAN + LEAN * (1. - sailed),
            ..layout.boat
        };
        let thrown = ease_both((share - 0.8) / 0.2);
        let end = mix_points(boat.bow(), layout.post, thrown);
        Self {
            sea: Sea {
                left: Shore::straight(0.),
                right,
                height,
                boat,
                wave: wave_height(SWELL),
                phase: share * WAVES_RUN,
            },
            line: (thrown > 0.).then_some((end, thrown)),
            post: (post_bounds(&layout), 1.),
        }
    }

    /// How the harbor goes on once the boat is home: it still rocks, the waves still run.
    pub fn dock(harbor: &mut Harbor) {
        harbor.dock(HOME_LEAN, WAVES_RUN, SWELL);
    }

    /// Draws the moment.
    pub fn paint(&self, theme: &Theme, window: &mut Window) {
        let colors = &BrandColors::of(theme);
        self.sea.paint(colors, window, |window| {
            if let Some((end, shown)) = self.line {
                let color = colors.fold.opacity(shown);
                paint_mooring(&self.sea.boat, end, color, window);
            }
        });
        let (post, shown) = self.post;
        let post = fill(post, theme.background.opacity(shown));
        window.paint_quad(post.corner_radii(theme.radius));
    }
}

/// The boat comes home still leaning a little: it rocks upright at the quay.
const HOME_LEAN: f32 = 0.05;

/// The waterline, riding on the waves; level at both ends of the way.
fn ride(layout: &HarborLayout, share: f32) -> Pixels {
    let free = (share * PI).sin();
    layout.boat.center.y + layout.boat.width * (RIDE * free * (share * TAU * 1.6).sin())
}

fn mix(from: f32, to: f32, share: f32) -> f32 {
    from + (to - from) * share
}

fn mix_points(from: Point<Pixels>, to: Point<Pixels>, share: f32) -> Point<Pixels> {
    from + (to - from) * share
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    const WINDOWS: [(f32, f32); 4] = [(720., 480.), (900., 1400.), (1600., 960.), (3840., 2160.)];

    fn windows() -> impl Iterator<Item = Size<Pixels>> {
        WINDOWS.into_iter().map(|(w, h)| size(px(w), px(h)))
    }

    fn shares() -> impl Iterator<Item = f32> {
        (0..=200).map(|step| step as f32 / 200.)
    }

    #[test]
    fn the_way_out_starts_at_the_quay_and_leaves_nothing_behind() {
        for window in windows() {
            let layout = HarborLayout::of(window);
            let start = Voyage::out(0., window, &Harbor::default());
            assert_eq!(start.sea.right.x, f32::from(layout.sea.size.width));
            assert_eq!((start.sea.right.swing, start.sea.boat), (0., layout.boat));
            assert!(start.sea.left.x + start.sea.left.swing * 1.35 <= 0.);
            let end = Voyage::out(1., window, &Harbor::default());
            let width = f32::from(window.width);
            assert!(end.sea.left.x - end.sea.left.swing * 1.35 >= width);
            assert!(end.line.is_none());
        }
    }

    #[test]
    fn the_sea_covers_the_quay_before_that_is_taken_away() {
        for window in windows() {
            let sea = Voyage::out(QUAY_GONE, window, &Harbor::default()).sea;
            assert!(sea.right.x - sea.right.swing * 1.35 >= f32::from(window.width));
        }
    }

    #[test]
    fn the_sea_never_leaves_before_the_boat() {
        for window in windows() {
            for share in shares() {
                let sea = Voyage::out(share, window, &Harbor::default()).sea;
                let stern = f32::from(sea.boat.center.x - sea.boat.width / 2.);
                let edge = sea.left.x + sea.left.swing * 1.35;
                let gone = stern > f32::from(window.width);
                assert!(gone || edge <= stern, "{window:?} at {share}");
            }
        }
    }

    #[test]
    fn the_boat_comes_home_to_its_berth() {
        for window in windows() {
            let layout = HarborLayout::of(window);
            let start = Voyage::home(0., window).sea;
            assert!(start.right.x + start.right.swing * 1.35 <= 0., "no sea yet");
            let end = Voyage::home(1., window);
            let mut harbor = Harbor::default();
            Voyage::dock(&mut harbor);
            let off = end.sea.boat.center - layout.boat.center;
            assert!(off.x.abs() < px(0.01) && off.y.abs() < px(0.01));
            assert_eq!(end.sea.boat.tilt, harbor.lean());
            assert_eq!((end.sea.phase, end.sea.wave), harbor.waves());
            let shore = end.sea.right;
            let edge = f32::from(layout.sea.size.width);
            assert!(
                (shore.x - edge).abs() < 0.01 && shore.swing == 0.,
                "{shore:?}"
            );
            let (line_end, shown) = end.line.expect("the line is made fast");
            let off = line_end - layout.post;
            assert!(off.x.abs() < px(0.01) && off.y.abs() < px(0.01) && shown == 1.);
        }
    }
}
