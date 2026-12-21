//! Scrolling: the wheel (scrollback, or reports and arrow keys for full-screen apps), the
//! scrollbar thumb, and the scroll actions.

use super::TerminalView;
use crate::actions::{
    ScrollLineDown, ScrollLineUp, ScrollPageDown, ScrollPageUp, ScrollToBottom, ScrollToTop,
};
use gpui::{Context, Pixels, Point, ScrollDelta, ScrollEvent, Window};
use moorline_api::term::{Key, Modifiers, MouseAction, MouseButton as TermButton, MouseReporting};

/// Wheel reports (or arrow keys) sent for one scroll event at most.
const MAX_WHEEL_STEPS: u64 = 10;

impl TerminalView {
    pub(super) fn on_scroll(
        &mut self,
        event: &ScrollEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(steps) = self.wheel_steps(event) else {
            return;
        };
        cx.stop_propagation();
        let (reporting, alt_screen) = {
            let model = self.model.lock();
            (model.mouse_reporting(), model.is_alt_screen())
        };
        let up = steps > 0;
        let count = steps.unsigned_abs().min(MAX_WHEEL_STEPS);
        if reporting != MouseReporting::Off && !event.modifiers.shift {
            let button = if up {
                TermButton::WheelUp
            } else {
                TermButton::WheelDown
            };
            for _ in 0..count {
                self.report_mouse(button, MouseAction::Press, event.position, &event.modifiers);
            }
        } else if alt_screen {
            // Alternate scroll: the wheel moves through less, man or vim with arrow keys.
            let key = if up { Key::Up } else { Key::Down };
            let one = self.model.lock().encode_key(&key, Modifiers::default());
            self.send_to_shell(one.repeat(usize::try_from(count).unwrap_or(1)));
        } else if event.delta.precise() || cx.reduce_motion() {
            self.scroll_by(steps, cx);
        } else {
            self.send_scrollback(steps, cx);
        }
    }

    /// Whole lines the wheel moved; trackpad fractions add up across events.
    fn wheel_steps(&mut self, event: &ScrollEvent) -> Option<i64> {
        let geometry = self.draw.geometry?;
        let lines = match event.delta {
            ScrollDelta::Lines(delta) => delta.y,
            ScrollDelta::Pixels(delta) => delta.y / geometry.cell.height,
        };
        self.pointer.scroll_remainder += lines;
        let whole = self.pointer.scroll_remainder.trunc();
        self.pointer.scroll_remainder -= whole;
        Some(whole as i64).filter(|steps| *steps != 0)
    }

    /// Scrolls the scrollback by `lines` (positive: up into older output).
    pub(super) fn scroll_by(&mut self, lines: i64, cx: &mut Context<Self>) {
        let current = i64::try_from(self.scroll_offset()).unwrap_or(0);
        let target = current.saturating_add(lines).max(0);
        self.scroll_to(usize::try_from(target).unwrap_or(0), cx);
    }

    fn page_lines(&self) -> i64 {
        i64::from(self.model.lock().size().rows.saturating_sub(1).max(1))
    }

    pub(super) fn scroll_line_up(
        &mut self,
        _: &ScrollLineUp,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.scroll_by(1, cx);
    }

    pub(super) fn scroll_line_down(
        &mut self,
        _: &ScrollLineDown,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.scroll_by(-1, cx);
    }

    pub(super) fn scroll_page_up(
        &mut self,
        _: &ScrollPageUp,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let page = self.page_lines();
        self.scroll_by(page, cx);
    }

    pub(super) fn scroll_page_down(
        &mut self,
        _: &ScrollPageDown,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let page = self.page_lines();
        self.scroll_by(-page, cx);
    }

    pub(super) fn scroll_to_top(
        &mut self,
        _: &ScrollToTop,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let top = self.scrollback_len();
        self.scroll_to(top, cx);
    }

    pub(super) fn scroll_to_bottom(
        &mut self,
        _: &ScrollToBottom,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.scroll_to(0, cx);
    }

    pub(super) fn scrollbar_near(&self, pointer: Option<Point<Pixels>>) -> bool {
        match (self.draw.scrollbar, pointer) {
            (Some(layout), Some(pointer)) => layout.near(pointer.x),
            _ => false,
        }
    }

    /// Starts dragging the thumb; a press on the track first jumps the thumb there.
    pub(super) fn start_scrollbar_drag(
        &mut self,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(layout) = self.draw.scrollbar else {
            return false;
        };
        if !layout.track.contains(&position) || self.model.lock().is_alt_screen() {
            return false;
        }
        let grab = if layout.thumb.contains(&position) {
            position.y - layout.thumb.top()
        } else {
            layout.thumb.size.height / 2.0
        };
        self.pointer.scrollbar_drag = Some(grab);
        self.drag_scrollbar(position.y - grab, cx);
        true
    }

    pub(super) fn drag_scrollbar(&mut self, thumb_top: Pixels, cx: &mut Context<Self>) {
        let Some(layout) = self.draw.scrollbar else {
            return;
        };
        let offset = layout.offset_for(thumb_top, self.scrollback_len());
        self.scroll_to(offset, cx);
    }
}
