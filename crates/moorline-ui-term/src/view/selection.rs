//! Selecting with the mouse: drag (Alt for a block), double click for a word, triple for a
//! line, Shift+click to extend; past the top or bottom edge the view scrolls along.

use super::TerminalView;
use super::keyboard::viewport_of;
use crate::render::GridGeometry;
use gpui::{Context, MouseDownEvent, Pixels, Point, Window};
use moorline_api::term::{GridPoint, SelectionMode};
use std::time::Duration;

/// Autoscroll speed while dragging a selection past an edge.
const AUTOSCROLL_INTERVAL: Duration = Duration::from_millis(50);

/// A selection being made, anchored in absolute lines so scrolling does not move the anchor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SelectionDrag {
    pub anchor: (i64, u16),
    pub mode: SelectionMode,
    /// The pointer left the anchor cell (a plain click selects nothing).
    pub dragged: bool,
    /// The button is still down.
    pub active: bool,
}

fn mode_for(event: &MouseDownEvent) -> SelectionMode {
    match event.click_count {
        2 => SelectionMode::Word,
        n if n >= 3 => SelectionMode::Line,
        _ if event.modifiers.alt => SelectionMode::Block,
        _ => SelectionMode::Simple,
    }
}

impl TerminalView {
    pub(super) fn start_selection(
        &mut self,
        event: &MouseDownEvent,
        geometry: &GridGeometry,
        cx: &mut Context<Self>,
    ) {
        let hit = geometry.hit(event.position);
        let point = GridPoint {
            row: hit.row.clamp(0, i64::from(geometry.rows) - 1),
            col: hit.col,
        };
        if event.modifiers.shift && self.pointer.selection.is_some() {
            self.extend_selection(event.position, cx);
            return;
        }
        let mode = mode_for(event);
        let viewport = {
            let mut model = self.model.lock();
            match mode {
                SelectionMode::Word | SelectionMode::Line => model.select(point, point, mode),
                SelectionMode::Simple | SelectionMode::Block => model.clear_selection(),
            }
            viewport_of(model.as_ref())
        };
        self.pointer.selection = Some(SelectionDrag {
            anchor: (viewport.abs_line(point.row), point.col),
            mode,
            dragged: matches!(mode, SelectionMode::Word | SelectionMode::Line),
            active: true,
        });
        self.pointer.block_selection = mode == SelectionMode::Block;
        cx.notify();
    }

    pub(super) fn extend_selection(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let (Some(geometry), Some(mut drag)) = (self.draw.geometry, self.pointer.selection) else {
            return;
        };
        let hit = geometry.hit(position);
        let row = hit.row.clamp(0, i64::from(geometry.rows) - 1);
        let mut model = self.model.lock();
        let viewport = viewport_of(model.as_ref());
        let anchor = GridPoint {
            row: viewport.row_of(drag.anchor.0),
            col: drag.anchor.1,
        };
        if !drag.dragged && (anchor.row, anchor.col) == (row, hit.col) {
            return;
        }
        drag.dragged = true;
        drag.active = true;
        model.select(anchor, GridPoint { row, col: hit.col }, drag.mode);
        drop(model);
        self.pointer.selection = Some(drag);
        cx.notify();
    }

    /// The button is up: no more extending or scrolling along.
    pub(super) fn end_selection_drag(&mut self) {
        self.pointer.autoscroll = None;
        if let Some(drag) = self.pointer.selection.as_mut() {
            drag.active = false;
        }
    }

    /// While the pointer is above or below the grid during a selection, scroll that way.
    pub(super) fn autoscroll_if_outside(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(geometry) = self.draw.geometry else {
            return;
        };
        let hit = geometry.hit(position);
        let direction = if hit.row < 0 {
            1
        } else if hit.row >= i64::from(geometry.rows) {
            -1
        } else {
            self.pointer.autoscroll = None;
            return;
        };
        if self.pointer.autoscroll.is_some() {
            return;
        }
        self.pointer.autoscroll = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(AUTOSCROLL_INTERVAL).await;
                let step = this.update(cx, |this, cx| {
                    let Some(pointer) = this.pointer.position else {
                        return false;
                    };
                    this.scroll_by(direction, cx);
                    this.extend_selection(pointer, cx);
                    true
                });
                if !matches!(step, Ok(true)) {
                    break;
                }
            }
        }));
    }
}
