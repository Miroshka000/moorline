//! The thin scrollbar over the right padding: where the thumb is and which scroll offset a
//! drag position means.

use crate::search::Viewport;
use gpui::{Bounds, Pixels, point, px, size};

/// Thumb width.
const WIDTH: Pixels = px(6.);
/// Gap between the thumb and the element edges.
const INSET: Pixels = px(2.);
/// Shortest thumb.
const MIN_THUMB: Pixels = px(24.);

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ScrollbarLayout {
    pub track: Bounds<Pixels>,
    pub thumb: Bounds<Pixels>,
}

impl ScrollbarLayout {
    /// The scrollbar along the right edge of `bounds`, or `None` without scrollback.
    pub(crate) fn new(bounds: Bounds<Pixels>, viewport: Viewport) -> Option<Self> {
        if viewport.scrollback_len == 0 || bounds.size.height <= MIN_THUMB + INSET * 2.0 {
            return None;
        }
        let track = Bounds::new(
            point(bounds.right() - WIDTH - INSET, bounds.top() + INSET),
            size(WIDTH, bounds.size.height - INSET * 2.0),
        );
        let total = (viewport.scrollback_len + usize::from(viewport.rows)) as f32;
        let thumb_height = (track.size.height * (f32::from(viewport.rows) / total))
            .max(MIN_THUMB)
            .min(track.size.height);
        let travel = track.size.height - thumb_height;
        let from_top = 1.0
            - viewport.scroll_offset.min(viewport.scrollback_len) as f32
                / viewport.scrollback_len as f32;
        let thumb = Bounds::new(
            point(track.left(), track.top() + travel * from_top),
            size(WIDTH, thumb_height),
        );
        Some(Self { track, thumb })
    }

    /// The scroll offset that puts the top of the thumb at `thumb_top`.
    pub(crate) fn offset_for(&self, thumb_top: Pixels, scrollback_len: usize) -> usize {
        let travel = self.track.size.height - self.thumb.size.height;
        if travel <= Pixels::ZERO {
            return 0;
        }
        let fraction = ((thumb_top - self.track.top()) / travel).clamp(0.0, 1.0);
        ((1.0 - fraction) * scrollback_len as f32).round() as usize
    }

    /// Whether `x` is close enough to the right edge to show the scrollbar.
    pub(crate) fn near(&self, x: Pixels) -> bool {
        x >= self.track.left() - WIDTH * 2.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds() -> Bounds<Pixels> {
        Bounds::new(point(px(0.), px(0.)), size(px(400.), px(204.)))
    }

    fn viewport(offset: usize) -> Viewport {
        Viewport {
            scrollback_len: 1000,
            scroll_offset: offset,
            rows: 20,
        }
    }

    #[test]
    fn thumb_sits_at_the_bottom_when_live_and_top_when_scrolled_back() {
        let live = ScrollbarLayout::new(bounds(), viewport(0)).unwrap();
        assert_eq!(live.thumb.size.height, MIN_THUMB);
        assert_eq!(live.thumb.bottom(), live.track.bottom());
        let oldest = ScrollbarLayout::new(bounds(), viewport(1000)).unwrap();
        assert_eq!(oldest.thumb.top(), oldest.track.top());
        assert!(
            ScrollbarLayout::new(
                bounds(),
                Viewport {
                    scrollback_len: 0,
                    ..viewport(0)
                }
            )
            .is_none()
        );
    }

    #[test]
    fn dragging_the_thumb_maps_back_to_offsets() {
        let layout = ScrollbarLayout::new(bounds(), viewport(0)).unwrap();
        assert_eq!(layout.offset_for(layout.track.top(), 1000), 1000);
        assert_eq!(layout.offset_for(layout.track.bottom(), 1000), 0);
        let middle =
            layout.track.top() + (layout.track.size.height - layout.thumb.size.height) / 2.0;
        assert_eq!(layout.offset_for(middle, 1000), 500);
    }
}
