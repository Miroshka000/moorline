//! [`TerminalModel`] for [`WeztermTerminal`]: what the view calls.

use super::images::placements;
use super::input;
use super::model::{WeztermTerminal, terminal_size};
use super::runs::visible_lines;
use super::search::search;
use super::selection::Selection;
use super::text::{Point, hyperlink_at, text_between};
use super::viewport::{cursor, scrollback_len, to_stable};
use moorline_api::term::{
    CommandZone, Cursor, Damage, GridPoint, ImagePlacement, Key, Line, Modifiers, MouseAction,
    MouseButton, MouseReporting, Outbound, SearchMatch, SelectionMode, TermEvent, TermSize,
    TerminalModel,
};
use std::sync::Arc;

impl TerminalModel for WeztermTerminal {
    fn advance(&mut self, bytes: &[u8]) -> Outbound {
        self.feed(bytes)
    }

    fn resize(&mut self, size: TermSize) {
        self.term.get_mut().resize(terminal_size(size));
        self.size = size;
        self.viewport.follow_output();
        self.selection = None;
        self.damage.invalidate();
    }

    fn size(&self) -> TermSize {
        self.size
    }

    fn visible_lines(&self) -> Vec<Line> {
        let top = self.top();
        visible_lines(&mut self.term.borrow_mut(), top, &self.palette)
    }

    fn images(&self) -> Vec<ImagePlacement> {
        let top = self.top();
        let mut term = self.term.borrow_mut();
        let screen = term.screen_mut();
        let rows = top..to_stable(i64::try_from(screen.physical_rows).unwrap_or(0), top);
        placements(screen, rows, &mut self.images.borrow_mut())
    }

    fn cursor(&self) -> Cursor {
        cursor(&self.term.borrow(), &self.viewport)
    }

    fn take_damage(&mut self) -> Damage {
        self.damage.take(self.term.get_mut(), &self.viewport)
    }

    fn take_events(&mut self) -> Vec<TermEvent> {
        self.events.take()
    }

    fn title(&self) -> String {
        self.title.current()
    }

    fn is_alt_screen(&self) -> bool {
        self.term.borrow().is_alt_screen_active()
    }

    fn encode_key(&self, key: &Key, mods: Modifiers) -> Outbound {
        input::encode_key(&mut self.term.borrow_mut(), &self.replies, key, mods)
    }

    fn encode_paste(&self, text: &str) -> Outbound {
        input::encode_paste(&mut self.term.borrow_mut(), &self.replies, text)
    }

    fn encode_mouse(
        &self,
        button: MouseButton,
        action: MouseAction,
        at: GridPoint,
        mods: Modifiers,
    ) -> Option<Outbound> {
        let offset = i64::try_from(self.scroll_offset()).unwrap_or(i64::MAX);
        // Viewport row → row of the live screen; the scrollback is not the app's.
        let y = at.row.checked_sub(offset).filter(|y| *y >= 0)?;
        let at = (usize::from(at.col), y);
        let mut term = self.term.borrow_mut();
        input::encode_mouse(&mut term, &self.replies, (button, action), at, mods)
    }

    fn mouse_reporting(&self) -> MouseReporting {
        input::mouse_reporting(&self.term.borrow())
    }

    fn encode_focus(&self, focused: bool) -> Option<Outbound> {
        input::encode_focus(&mut self.term.borrow_mut(), &self.replies, focused)
    }

    fn scrollback_len(&self) -> usize {
        scrollback_len(self.term.borrow().screen())
    }

    fn scroll_offset(&self) -> usize {
        self.viewport.offset(self.term.borrow().screen())
    }

    fn scroll_to(&mut self, offset: usize) {
        self.viewport
            .scroll_to(self.term.get_mut().screen(), offset);
    }

    fn select(&mut self, from: GridPoint, to: GridPoint, mode: SelectionMode) {
        self.selection = Some(Selection::new(self.point(from), self.point(to), mode));
    }

    fn clear_selection(&mut self) {
        self.selection = None;
    }

    fn selection_text(&self) -> Option<String> {
        self.selection?.text(self.term.borrow_mut().screen_mut())
    }

    fn selection_range(&self) -> Option<(GridPoint, GridPoint)> {
        let top = self.top();
        self.selection?
            .grid_bounds(self.term.borrow_mut().screen_mut(), top)
    }

    fn search(&self, pattern: &str, regex: bool, case_sensitive: bool) -> Vec<SearchMatch> {
        let top = self.top();
        let mut term = self.term.borrow_mut();
        search(term.screen_mut(), top, pattern, regex, case_sensitive)
    }

    fn hyperlink_at(&self, at: GridPoint) -> Option<Arc<str>> {
        let point = self.point(at);
        hyperlink_at(self.term.borrow_mut().screen_mut(), point)
    }

    fn command_zones(&self) -> Vec<CommandZone> {
        if self.is_alt_screen() {
            return Vec::new();
        }
        self.zones.command_zones(self.top())
    }

    fn text_in_rows(&self, from: i64, to: i64) -> String {
        let start = self.point(GridPoint { row: from, col: 0 });
        let end = Point {
            col: usize::MAX,
            ..self.point(GridPoint { row: to, col: 0 })
        };
        text_between(self.term.borrow_mut().screen_mut(), start, end)
    }
}
