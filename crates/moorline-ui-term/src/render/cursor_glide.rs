//! The cursor does not jump from cell to cell: it glides there in a few frames, as fast as one
//! types.

use super::{GridGeometry, PreparedCursor};
use gpui::{Pixels, Point, SpringConfig, SpringState, point, px};
use std::time::Instant;

/// How long the way of the cursor feels, in seconds. Short: nobody may wait for it.
const PERIOD: f32 = 0.14;
/// This close to its cell, in cells, it has arrived.
const ARRIVED: f32 = 0.04;

/// What the last frame knew about the cursor.
#[derive(Debug, Default)]
pub(crate) struct CursorGlide {
    /// The cell it belongs to, and the view of the grid that cell was counted in.
    cell: Option<(CursorCell, GridView)>,
    /// How far behind its cell it is, in cells.
    behind: [f32; 2],
    speed: [f32; 2],
    stepped: Option<Instant>,
}

/// A cell of the grid as the cursor counts it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CursorCell {
    pub row: i64,
    pub col: u16,
}

/// How the grid is looked at. When this changes, cells move and the cursor with them: that is not
/// a way of its own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GridView {
    pub cols: u16,
    pub rows: u16,
    pub scroll_offset: usize,
}

impl CursorGlide {
    /// Puts `cursor`, which belongs to `cell`, where it is on its way there at `now`. `true` while
    /// it is on its way.
    pub(crate) fn follow(
        &mut self,
        cursor: &mut PreparedCursor,
        cell: CursorCell,
        view: GridView,
        geometry: &GridGeometry,
        now: Instant,
    ) -> bool {
        self.go_on(now);
        match self.cell.replace((cell, view)) {
            Some((was, seen)) if seen == view => {
                self.behind[0] += f32::from(was.col) - f32::from(cell.col);
                self.behind[1] += (was.row - cell.row) as f32;
            }
            _ => self.rest(),
        }
        let moving = self.is_moving();
        if moving {
            self.stepped = Some(now);
            cursor.bounds.origin += self.offset(geometry);
            cursor.on_its_way = true;
        } else {
            self.rest();
        }
        moving
    }

    /// The cursor does not show in this frame, or must not move: it starts from wherever it shows
    /// next.
    pub(crate) fn forget(&mut self) {
        *self = Self::default();
    }

    fn rest(&mut self) {
        (self.behind, self.speed, self.stepped) = ([0.; 2], [0.; 2], None);
    }

    fn go_on(&mut self, now: Instant) {
        let Some(last) = self.stepped else {
            return;
        };
        let seconds = now.saturating_duration_since(last).as_secs_f32();
        for (behind, speed) in self.behind.iter_mut().zip(&mut self.speed) {
            let state = SpringState {
                position: *behind,
                velocity: *speed,
            };
            let state = spring().step(state, 0., seconds);
            (*behind, *speed) = (state.position, state.velocity);
        }
    }

    fn is_moving(&self) -> bool {
        self.behind.iter().any(|behind| behind.abs() > ARRIVED)
    }

    fn offset(&self, geometry: &GridGeometry) -> Point<Pixels> {
        let [x, y] = self.behind;
        point(
            px(x * f32::from(geometry.cell.width)),
            px(y * f32::from(geometry.cell.height)),
        )
    }
}

fn spring() -> SpringConfig {
    let frequency = std::f32::consts::TAU / PERIOD;
    SpringConfig::new(frequency * frequency, 2. * frequency, 1.)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Bounds, size};
    use moorline_api::term::CursorShape;
    use std::time::Duration;

    const FRAME: Duration = Duration::from_millis(16);
    const VIEW: GridView = GridView {
        cols: 80,
        rows: 24,
        scroll_offset: 0,
    };

    fn geometry() -> GridGeometry {
        GridGeometry {
            origin: point(px(0.), px(0.)),
            cell: size(px(8.), px(16.)),
            cols: 80,
            rows: 24,
        }
    }

    fn draw(glide: &mut CursorGlide, col: u16, view: GridView, now: Instant) -> (f32, bool) {
        let left = px(8. * f32::from(col));
        let mut cursor = PreparedCursor {
            bounds: Bounds::new(point(left, px(0.)), size(px(8.), px(16.))),
            shape: CursorShape::Block,
            filled: true,
            on_its_way: false,
            color: gpui::white(),
            glyph: None,
        };
        let cell = CursorCell { row: 0, col };
        let moving = glide.follow(&mut cursor, cell, view, &geometry(), now);
        assert_eq!(moving, cursor.on_its_way);
        (f32::from(cursor.bounds.left()), moving)
    }

    #[test]
    fn it_glides_to_the_next_cell_and_arrives() {
        let (mut glide, mut now) = (CursorGlide::default(), Instant::now());
        assert_eq!(draw(&mut glide, 4, VIEW, now), (32., false), "the first");
        let (left, moving) = draw(&mut glide, 6, VIEW, now);
        assert!(moving && left == 32., "it sets out from where it was");
        let mut before = left;
        let mut frames = 0;
        loop {
            now += FRAME;
            let (left, moving) = draw(&mut glide, 6, VIEW, now);
            assert!(left >= before, "it never turns back");
            before = left;
            frames += 1;
            if !moving {
                break;
            }
        }
        assert_eq!(before, 48.);
        assert!(frames <= 12, "{frames} frames for two cells");
    }

    #[test]
    fn scrolling_carries_it_along_without_a_way_of_its_own() {
        let (mut glide, now) = (CursorGlide::default(), Instant::now());
        draw(&mut glide, 4, VIEW, now);
        let scrolled = GridView {
            scroll_offset: 3,
            ..VIEW
        };
        assert_eq!(draw(&mut glide, 9, scrolled, now + FRAME), (72., false));
    }
}
