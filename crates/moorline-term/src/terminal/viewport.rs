//! Which rows the user looks at, and what changed there since the view last asked.
//!
//! The viewport follows output until the user scrolls back; then it stays on the same lines
//! (anchored by stable row) while output keeps arriving, until those lines leave the scrollback.

use moorline_api::term::{Cursor, CursorShape, Damage};
use termwiz::surface::{CursorShape as WzShape, CursorVisibility, SequenceNo};
use wezterm_term::{CursorPosition, Screen, StableRowIndex, Terminal};

/// Stable row of the first live (not scrolled back) row.
pub(super) fn live_top(screen: &Screen) -> StableRowIndex {
    screen.visible_row_to_stable_row(0)
}

/// Stable row of the oldest line still kept.
pub(super) fn oldest(screen: &Screen) -> StableRowIndex {
    screen.phys_to_stable_row_index(0)
}

pub(super) fn scrollback_len(screen: &Screen) -> usize {
    usize::try_from(live_top(screen) - oldest(screen)).unwrap_or(0)
}

/// Stable row ↔ viewport row (`i64` in the API; stable rows are `isize`, at most 64 bits).
pub(super) fn to_row(stable: StableRowIndex, top: StableRowIndex) -> i64 {
    i64::try_from(stable.saturating_sub(top)).unwrap_or(i64::MAX)
}

pub(super) fn to_stable(row: i64, top: StableRowIndex) -> StableRowIndex {
    top.saturating_add(isize::try_from(row).unwrap_or(isize::MAX))
}

#[derive(Debug, Default)]
pub(super) struct Viewport {
    /// Stable row shown at the top while the user is scrolled back.
    anchor: Option<StableRowIndex>,
}

impl Viewport {
    pub(super) fn top(&self, screen: &Screen) -> StableRowIndex {
        let live = live_top(screen);
        self.anchor
            .map_or(live, |anchor| anchor.clamp(oldest(screen), live))
    }

    pub(super) fn offset(&self, screen: &Screen) -> usize {
        usize::try_from(live_top(screen) - self.top(screen)).unwrap_or(0)
    }

    pub(super) fn scroll_to(&mut self, screen: &Screen, offset: usize) {
        let offset = offset.min(scrollback_len(screen));
        let offset = isize::try_from(offset).unwrap_or(0);
        self.anchor = (offset > 0).then(|| live_top(screen) - offset);
    }

    pub(super) fn follow_output(&mut self) {
        self.anchor = None;
    }
}

/// The cursor in viewport rows.
pub(super) fn cursor(term: &Terminal, viewport: &Viewport) -> Cursor {
    let screen = term.screen();
    let position = term.cursor_pos();
    let stable = live_top(screen).saturating_add(isize::try_from(position.y).unwrap_or(0));
    let (shape, blinking) = cursor_shape(&position);
    Cursor {
        row: to_row(stable, viewport.top(screen)),
        col: u16::try_from(position.x).unwrap_or(u16::MAX),
        shape,
        blinking,
    }
}

fn cursor_shape(position: &CursorPosition) -> (CursorShape, bool) {
    if position.visibility == CursorVisibility::Hidden {
        return (CursorShape::Hidden, false);
    }
    match position.shape {
        // DECSCUSR 0: the default is a blinking block.
        WzShape::Default | WzShape::BlinkingBlock => (CursorShape::Block, true),
        WzShape::SteadyBlock => (CursorShape::Block, false),
        WzShape::BlinkingUnderline => (CursorShape::Underline, true),
        WzShape::SteadyUnderline => (CursorShape::Underline, false),
        WzShape::BlinkingBar => (CursorShape::Bar, true),
        WzShape::SteadyBar => (CursorShape::Bar, false),
    }
}

/// Remembers what the view has seen, to report only what changed.
#[derive(Debug)]
pub(super) struct DamageTracker {
    seqno: SequenceNo,
    top: StableRowIndex,
    cursor: Option<Cursor>,
    full: bool,
}

impl Default for DamageTracker {
    fn default() -> Self {
        Self {
            seqno: 0,
            top: 0,
            cursor: None,
            full: true,
        }
    }
}

impl DamageTracker {
    /// Everything has to be drawn again (resize, other screen, palette, scrolling jump).
    pub(super) fn invalidate(&mut self) {
        self.full = true;
    }

    pub(super) fn take(&mut self, term: &Terminal, viewport: &Viewport) -> Damage {
        let screen = term.screen();
        let top = viewport.top(screen);
        let rows = i64::try_from(screen.physical_rows).unwrap_or(i64::MAX);
        let scrolled_by = to_row(top, self.top);
        let cursor = cursor(term, viewport);
        let full = self.full || scrolled_by.abs() >= rows;
        let damaged = if full {
            Vec::new()
        } else {
            self.damaged_rows(screen, top, rows, scrolled_by, &cursor)
        };
        self.full = false;
        self.seqno = term.current_seqno();
        self.top = top;
        self.cursor = Some(cursor);
        Damage {
            full,
            rows: damaged,
            scrolled_by,
        }
    }

    fn damaged_rows(
        &self,
        screen: &Screen,
        top: StableRowIndex,
        rows: i64,
        scrolled_by: i64,
        cursor: &Cursor,
    ) -> Vec<i64> {
        let bottom = to_stable(rows, top);
        let mut damaged: Vec<i64> = screen
            .get_changed_stable_rows(top..bottom, self.seqno)
            .into_iter()
            .map(|stable| to_row(stable, top))
            .collect();
        // Rows that scrolled into view hold lines the view has not drawn at these positions.
        if scrolled_by > 0 {
            damaged.extend(rows - scrolled_by..rows);
        } else if scrolled_by < 0 {
            damaged.extend(0..-scrolled_by);
        }
        if self.cursor.as_ref() != Some(cursor) {
            if let Some(old) = &self.cursor {
                damaged.push(old.row - scrolled_by);
            }
            damaged.push(cursor.row);
        }
        damaged.retain(|row| (0..rows).contains(row));
        damaged.sort_unstable();
        damaged.dedup();
        damaged
    }
}
