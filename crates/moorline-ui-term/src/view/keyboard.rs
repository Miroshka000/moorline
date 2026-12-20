//! Keys and typed text on their way to the shell, and focus reports.

use super::{ShellState, TerminalView};
use crate::actions::Find;
use crate::keys::{KeyInput, classify};
use crate::links::LineText;
use crate::search::Viewport;
use gpui::{Context, KeyDownEvent, Keystroke, Window};
use moorline_api::term::{Key, Modifiers, TerminalModel};

/// Alt sends ESC-prefixed keys except on macOS, where Option types characters.
const ALT_IS_META: bool = !cfg!(target_os = "macos");

impl TerminalView {
    pub(super) fn on_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.marked_text.is_some() || event.prefer_character_input {
            return;
        }
        if !self.state.is_running() {
            let ended = matches!(
                self.state,
                ShellState::Exited { .. } | ShellState::Failed { .. }
            );
            if ended && event.keystroke.key == "enter" && !event.keystroke.modifiers.modified() {
                cx.stop_propagation();
                self.reopen(window, cx);
            }
            return;
        }
        if is_ctrl_c(&event.keystroke) && self.copy_selection(cx) {
            // The next Ctrl+C interrupts again.
            self.clear_selection(cx);
            cx.stop_propagation();
            return;
        }
        let KeyInput::Encoded(key, mods) = classify(&event.keystroke, ALT_IS_META) else {
            return;
        };
        if self.tui.key_pressed(&key, mods) {
            self.note_enter();
        }
        let bytes = self.model.lock().encode_key(&key, mods);
        self.send_input(bytes, cx);
        cx.stop_propagation();
    }

    /// Text from the input handler (typing, IME commits, dead keys).
    pub(super) fn type_text(&mut self, text: &str, cx: &mut Context<Self>) {
        if !self.state.is_running() || text.is_empty() {
            return;
        }
        self.tui.text_typed(text);
        let bytes: Vec<u8> = {
            let model = self.model.lock();
            text.chars()
                .flat_map(|c| {
                    let key = match c {
                        '\r' | '\n' => Key::Enter,
                        '\t' => Key::Tab,
                        c => Key::Char(c),
                    };
                    model.encode_key(&key, Modifiers::default())
                })
                .collect()
        };
        self.send_input(bytes, cx);
    }

    /// Sends what the user typed: back to the live screen, the selection goes away.
    pub(super) fn send_input(&mut self, bytes: Vec<u8>, cx: &mut Context<Self>) {
        if bytes.is_empty() {
            return;
        }
        let Some(writer) = &self.shell.writer else {
            return;
        };
        {
            let mut model = self.model.lock();
            if model.scroll_offset() != 0 {
                model.scroll_to(0);
            }
            if model.selection_range().is_some() {
                model.clear_selection();
            }
        }
        if !writer.send(bytes) {
            tracing::debug!("shell input closed");
        }
        self.pointer.selection = None;
        self.keep_cursor_visible();
        cx.notify();
    }

    /// The prompt line under the cursor when Enter goes to the shell; the line is read again
    /// as output arrives (the echo of a fast Enter comes after the key).
    fn note_enter(&mut self) {
        let seen = {
            let model = self.model.lock();
            let cursor = model.cursor();
            let viewport = viewport_of(model.as_ref());
            model
                .visible_lines()
                .into_iter()
                .find(|line| line.row == cursor.row)
                .map(|line| {
                    let text = LineText::from_line(&line);
                    let typed = text.text_before_col(cursor.col).to_owned();
                    (typed, viewport.abs_line(cursor.row))
                })
        };
        if let Some((line, abs_line)) = seen {
            self.tui.enter_pressed(&line, abs_line);
        }
    }

    pub(super) fn find(&mut self, _: &Find, window: &mut Window, cx: &mut Context<Self>) {
        self.open_search(window, cx);
    }

    pub(super) fn focus_changed(&mut self, focused: bool, _: &mut Window, cx: &mut Context<Self>) {
        self.focused = focused;
        self.keep_cursor_visible();
        let report = self.model.lock().encode_focus(focused);
        if let Some(bytes) = report {
            self.send_to_shell(bytes);
        }
        cx.notify();
    }
}

/// Ctrl+C on Windows and Linux copies when something is selected (Windows Terminal style);
/// without a selection it goes to the shell as usual.
fn is_ctrl_c(keystroke: &Keystroke) -> bool {
    let m = &keystroke.modifiers;
    !cfg!(target_os = "macos")
        && keystroke.key == "c"
        && m.control
        && !m.shift
        && !m.alt
        && !m.platform
}

pub(super) fn viewport_of(model: &dyn TerminalModel) -> Viewport {
    Viewport {
        scrollback_len: model.scrollback_len(),
        scroll_offset: model.scroll_offset(),
        rows: model.size().rows,
    }
}
