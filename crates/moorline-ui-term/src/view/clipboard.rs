//! Copy, paste and select all, from keys and from the mouse (right click, and the primary
//! selection on Linux). Paste cleans the text and asks first when the shell would run several
//! lines as they arrive.

use super::keyboard::viewport_of;
use super::{Prompt, TerminalView};
use crate::actions::{Copy, Paste, SelectAll};
use crate::paste::PasteText;
use gpui::{ClipboardItem, Context, Window};
use moorline_api::term::{GridPoint, SelectionMode};

/// What `encode_paste` starts with while the shell has bracketed paste on.
const BRACKETED_PASTE_START: &[u8] = b"\x1b[200~";

impl TerminalView {
    pub(super) fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.paste_text(&text, window, cx);
        }
    }

    /// Pastes `raw`; multi-line text asks first when the shell would run it line by line.
    pub(super) fn paste_text(&mut self, raw: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.state.is_running() {
            return;
        }
        let text = PasteText::new(raw);
        if text.is_empty() {
            return;
        }
        let bracketed = self
            .model
            .lock()
            .encode_paste("")
            .starts_with(BRACKETED_PASTE_START);
        if text.needs_confirmation(bracketed) {
            self.show_prompt(Prompt::Paste(text), true, window, cx);
        } else {
            self.write_paste(&text, cx);
        }
    }

    pub(super) fn write_paste(&mut self, text: &PasteText, cx: &mut Context<Self>) {
        let bytes = self.model.lock().encode_paste(text.as_str());
        self.send_input(bytes, cx);
    }

    pub(super) fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        self.copy_selection(cx);
    }

    /// Copies the selection; false when there is none.
    pub(super) fn copy_selection(&mut self, cx: &mut Context<Self>) -> bool {
        let text = self.model.lock().selection_text().filter(|t| !t.is_empty());
        let Some(text) = text else {
            return false;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        true
    }

    pub(super) fn clear_selection(&mut self, cx: &mut Context<Self>) {
        self.model.lock().clear_selection();
        self.pointer.selection = None;
        cx.notify();
    }

    pub(super) fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        {
            let mut model = self.model.lock();
            let size = model.size();
            let viewport = viewport_of(model.as_ref());
            let from = GridPoint {
                row: viewport.row_of(0),
                col: 0,
            };
            let to = GridPoint {
                row: i64::from(size.rows) - 1,
                col: size.cols.saturating_sub(1),
            };
            model.select(from, to, SelectionMode::Simple);
        }
        self.pointer.block_selection = false;
        cx.notify();
    }

    /// Right click without a full-screen app: copy the selection, or paste when there is none
    /// (Windows Terminal style); macOS keeps right click for nothing.
    pub(super) fn right_click(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if cfg!(target_os = "macos") {
            return;
        }
        let selection = self.model.lock().selection_text().filter(|t| !t.is_empty());
        match selection {
            Some(text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.clear_selection(cx);
            }
            None => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.paste_text(&text, window, cx);
                }
            }
        }
    }

    /// Middle click pastes the primary selection (Linux).
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    pub(super) fn middle_click(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_primary().and_then(|item| item.text()) {
            self.paste_text(&text, window, cx);
        }
    }

    /// A finished selection becomes the primary selection (Linux).
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    pub(super) fn copy_to_primary(&self, cx: &mut Context<Self>) {
        if let Some(text) = self.model.lock().selection_text().filter(|t| !t.is_empty()) {
            cx.write_to_primary(ClipboardItem::new_string(text));
        }
    }
}
