//! What each parsed action does to the fake screen.

use super::parser::Action;
use super::{FakeTerminal, LineBuf};
use moorline_api::term::{CursorShape, MouseReporting, TermEvent};

/// Tab stops every eight columns.
const TAB_WIDTH: u16 = 8;

impl FakeTerminal {
    pub(super) fn apply(&mut self, action: Action, reply: &mut Vec<u8>) {
        match action {
            Action::Print(c) => self.print(c),
            Action::CarriageReturn => self.cursor_col = 0,
            Action::LineFeed => self.new_line(),
            Action::Backspace => self.cursor_col = self.cursor_col.saturating_sub(1),
            Action::Tab => {
                let next = (self.cursor_col / TAB_WIDTH + 1) * TAB_WIDTH;
                self.cursor_col = next.min(self.size.cols.saturating_sub(1));
            }
            Action::Bell => self.events.push(TermEvent::Bell),
            Action::Csi { params, final_byte } => self.csi(&params, final_byte, reply),
            Action::Osc(payload) => self.osc(&payload),
        }
    }

    fn print(&mut self, c: char) {
        if self.cursor_col >= self.size.cols.max(1) {
            self.new_line();
        }
        let col = self.cursor_col;
        let pen = self.pen.clone();
        if let Some(line) = self.lines.last_mut() {
            line.put(col, c, &pen);
        }
        self.cursor_col += 1;
        let row = self.to_row(self.lines.len().saturating_sub(1));
        if !self.damage.rows.contains(&row) {
            self.damage.rows.push(row);
        }
    }

    pub(super) fn new_line(&mut self) {
        self.lines.push(LineBuf::default());
        self.cursor_col = 0;
        if self.scroll_offset > 0 {
            self.scroll_offset += 1;
        }
        self.damage.scrolled_by += 1;
        self.damage.full = true;
        self.trim_scrollback();
    }

    /// Drops lines older than the scrollback limit and shifts what points at lines.
    fn trim_scrollback(&mut self) {
        let keep = self.max_scrollback + self.rows();
        let Some(excess) = self.lines.len().checked_sub(keep).filter(|&e| e > 0) else {
            return;
        };
        self.lines.drain(..excess);
        let excess_row = i64::try_from(excess).unwrap_or(i64::MAX);
        self.images.retain_mut(|image| {
            image.row -= excess_row;
            image.row >= 0
        });
        self.zones.retain_mut(|zone| {
            let Some(start) = zone.prompt_start.checked_sub(excess) else {
                return false;
            };
            zone.prompt_start = start;
            zone.output_start = zone.output_start.and_then(|l| l.checked_sub(excess));
            zone.output_end = zone.output_end.and_then(|l| l.checked_sub(excess));
            true
        });
        self.selection = None;
        self.scroll_offset = self.scroll_offset.min(self.scrollback_len_now());
    }

    fn scrollback_len_now(&self) -> usize {
        self.lines.len().saturating_sub(self.rows())
    }

    fn csi(&mut self, params: &str, final_byte: char, reply: &mut Vec<u8>) {
        match final_byte {
            'm' => self.pen.apply_sgr(params),
            'h' | 'l' => self.set_modes(params, final_byte == 'h'),
            'J' if params == "2" || params == "3" => self.clear_screen(params == "3"),
            'K' => self.erase_line(params),
            'G' => self.cursor_col = first_number(params).saturating_sub(1),
            'H' | 'f' => {
                let col = params.split(';').nth(1).and_then(|c| c.parse::<u16>().ok());
                self.cursor_col = col.unwrap_or(1).saturating_sub(1);
            }
            'n' if params == "6" => {
                let row = self.to_row(self.lines.len().saturating_sub(1)) + 1;
                let report = format!("\x1b[{row};{}R", self.cursor_col + 1);
                reply.extend_from_slice(report.as_bytes());
            }
            'n' if params == "5" => reply.extend_from_slice(b"\x1b[0n"),
            'c' if params.is_empty() || params == "0" => reply.extend_from_slice(b"\x1b[?62;22c"),
            'q' if params.ends_with(' ') => self.cursor_style(first_number(params.trim_end())),
            _ => {}
        }
    }

    fn set_modes(&mut self, params: &str, on: bool) {
        let Some(private) = params.strip_prefix('?') else {
            return;
        };
        for mode in private.split(';') {
            match mode {
                "1" => self.modes.app_cursor = on,
                "25" if on => self.cursor_shape = CursorShape::Block,
                "25" => self.cursor_shape = CursorShape::Hidden,
                "1000" => self.set_mouse(on, MouseReporting::Click),
                "1002" => self.set_mouse(on, MouseReporting::Drag),
                "1003" => self.set_mouse(on, MouseReporting::Motion),
                "1006" => self.modes.sgr_mouse = on,
                "1004" => self.modes.focus_events = on,
                "2004" => self.modes.bracketed_paste = on,
                "47" | "1047" | "1049" => self.alt_screen(on),
                _ => {}
            }
        }
    }

    fn set_mouse(&mut self, on: bool, mode: MouseReporting) {
        self.modes.mouse = if on { mode } else { MouseReporting::Off };
    }

    fn alt_screen(&mut self, on: bool) {
        if on == self.saved_main.is_some() {
            return;
        }
        if on {
            self.saved_main = Some(std::mem::replace(&mut self.lines, vec![LineBuf::default()]));
        } else if let Some(main) = self.saved_main.take() {
            self.lines = main;
        }
        self.cursor_col = 0;
        self.scroll_offset = 0;
        self.selection = None;
        self.damage.full = true;
        self.events.push(TermEvent::AltScreen(on));
    }

    fn clear_screen(&mut self, scrollback_too: bool) {
        let keep = if scrollback_too {
            0
        } else {
            self.scrollback_len_now()
        };
        self.lines.truncate(keep);
        self.lines.push(LineBuf::default());
        self.cursor_col = 0;
        self.scroll_offset = 0;
        self.damage.full = true;
    }

    fn erase_line(&mut self, params: &str) {
        let col = if params == "2" { 0 } else { self.cursor_col };
        if let Some(line) = self.lines.last_mut() {
            line.truncate(col);
        }
        self.damage.full = true;
    }

    fn cursor_style(&mut self, style: u16) {
        self.cursor_shape = match style {
            3 | 4 => CursorShape::Underline,
            5 | 6 => CursorShape::Bar,
            _ => CursorShape::Block,
        };
        self.cursor_blinking = style == 0 || style % 2 == 1;
    }
}

fn first_number(params: &str) -> u16 {
    params
        .split(';')
        .next()
        .and_then(|p| p.parse().ok())
        .unwrap_or(1)
}
