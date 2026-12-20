//! [`TerminalModel`] for [`FakeTerminal`]: thin wrappers over the parser, screen and selection code.

use super::{FakeTerminal, keys};
use moorline_api::term::{
    CommandZone, Cursor, Damage, GridPoint, ImagePlacement, Key, Line, Modifiers, MouseAction,
    MouseButton, MouseReporting, Outbound, SearchMatch, SelectionMode, TermEvent, TermSize,
    TerminalModel,
};
use std::sync::Arc;

impl TerminalModel for FakeTerminal {
    fn advance(&mut self, bytes: &[u8]) -> Outbound {
        let mut actions = Vec::new();
        self.parser.feed(bytes, &mut actions);
        let mut reply = Vec::new();
        for action in actions {
            self.apply(action, &mut reply);
        }
        reply
    }

    fn resize(&mut self, size: TermSize) {
        self.size = size;
        self.damage.full = true;
    }

    fn size(&self) -> TermSize {
        self.size
    }

    fn visible_lines(&self) -> Vec<Line> {
        let top = self.top();
        let end = (top + self.rows()).min(self.lines.len());
        (top..end)
            .map(|i| Line {
                row: self.to_row(i),
                runs: self.lines[i].runs.clone(),
                wrapped: false,
            })
            .collect()
    }

    fn images(&self) -> Vec<ImagePlacement> {
        self.images
            .iter()
            .map(|image| ImagePlacement {
                row: self.to_row(usize::try_from(image.row).unwrap_or(0)),
                ..image.clone()
            })
            .collect()
    }

    fn cursor(&self) -> Cursor {
        Cursor {
            row: self.to_row(self.lines.len().saturating_sub(1)),
            col: self.cursor_col,
            shape: self.cursor_shape,
            blinking: self.cursor_blinking,
        }
    }

    fn take_damage(&mut self) -> Damage {
        std::mem::take(&mut self.damage)
    }

    fn take_events(&mut self) -> Vec<TermEvent> {
        std::mem::take(&mut self.events)
    }

    fn title(&self) -> String {
        self.title.clone()
    }

    fn is_alt_screen(&self) -> bool {
        self.saved_main.is_some()
    }

    fn encode_key(&self, key: &Key, mods: Modifiers) -> Outbound {
        keys::encode_key(key, mods, self.modes.app_cursor)
    }

    fn encode_paste(&self, text: &str) -> Outbound {
        keys::encode_paste(text, self.modes.bracketed_paste)
    }

    fn encode_mouse(
        &self,
        button: MouseButton,
        action: MouseAction,
        at: GridPoint,
        mods: Modifiers,
    ) -> Option<Outbound> {
        keys::encode_mouse(&self.modes, button, action, at, mods)
    }

    fn mouse_reporting(&self) -> MouseReporting {
        self.modes.mouse
    }

    fn encode_focus(&self, focused: bool) -> Option<Outbound> {
        let sequence: &[u8] = if focused { b"\x1b[I" } else { b"\x1b[O" };
        self.modes.focus_events.then(|| sequence.to_vec())
    }

    fn scrollback_len(&self) -> usize {
        self.lines.len().saturating_sub(self.rows())
    }

    fn scroll_offset(&self) -> usize {
        self.scroll_offset
    }

    fn scroll_to(&mut self, offset: usize) {
        self.scroll_offset = offset.min(self.scrollback_len());
        self.damage.full = true;
    }

    fn select(&mut self, from: GridPoint, to: GridPoint, mode: SelectionMode) {
        self.select_points(from, to, mode);
    }

    fn clear_selection(&mut self) {
        self.selection = None;
    }

    fn selection_text(&self) -> Option<String> {
        self.selected_text()
    }

    fn selection_range(&self) -> Option<(GridPoint, GridPoint)> {
        self.selected_range()
    }

    fn search(&self, pattern: &str, regex: bool, case_sensitive: bool) -> Vec<SearchMatch> {
        self.find(pattern, regex, case_sensitive)
    }

    fn hyperlink_at(&self, at: GridPoint) -> Option<Arc<str>> {
        self.to_line(at.row)
            .and_then(|line| self.lines[line].hyperlink_at(at.col))
    }

    fn command_zones(&self) -> Vec<CommandZone> {
        self.zones
            .iter()
            .map(|zone| CommandZone {
                prompt_start: self.to_row(zone.prompt_start),
                output_start: zone.output_start.map(|l| self.to_row(l)),
                output_end: zone.output_end.map(|l| self.to_row(l)),
                exit_code: zone.exit_code,
                command: None,
            })
            .collect()
    }

    fn text_in_rows(&self, from: i64, to: i64) -> String {
        (from..=to)
            .filter_map(|row| self.to_line(row))
            .map(|line| self.lines[line].text())
            .collect::<Vec<_>>()
            .join("\n")
    }
}
