//! What the app can ask a terminal view and tell it to do: title, directory, session, screen
//! text, scrolling, the TUI profile, typing a snippet, pressing a key, reopening the shell.

use super::{ShellState, TerminalView};
use crate::paste::PasteText;
use gpui::{Context, Window};
use moorline_api::ids::SessionId;
use moorline_api::term::{Key, Modifiers, TuiProfile};

impl TerminalView {
    /// The title the remote set (remote text).
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The shell's directory from OSC 7.
    pub fn working_directory(&self) -> Option<&str> {
        self.cwd.as_deref()
    }

    /// The SSH session of a remote terminal.
    pub fn session(&self) -> Option<SessionId> {
        self.shell.lease.as_ref().map(|lease| lease.id)
    }

    /// The text of the visible rows, one line each.
    pub fn screen_text(&self) -> String {
        let model = self.model.lock();
        let rows = i64::from(model.size().rows);
        model.text_in_rows(0, rows - 1)
    }

    /// Lines in the scrollback above the screen.
    pub fn scrollback_len(&self) -> usize {
        self.model.lock().scrollback_len()
    }

    /// Lines the view is scrolled up from the live screen.
    pub fn scroll_offset(&self) -> usize {
        self.model.lock().scroll_offset()
    }

    /// Scrolls to `offset` lines above the live screen (0 = live).
    pub fn scroll_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        let mut model = self.model.lock();
        let offset = offset.min(model.scrollback_len());
        if offset != model.scroll_offset() {
            model.scroll_to(offset);
            cx.notify();
        }
    }

    /// The TUI button profile shown over a full-screen app, if any.
    pub fn tui_profile(&self) -> Option<&TuiProfile> {
        self.tui.profile()
    }

    /// Types `text` into the shell as a paste (bracketed when the shell asked for it), e.g. a
    /// snippet. It does not ask about line breaks: the caller chose the text.
    pub fn send_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.write_paste(&PasteText::new(text), cx);
    }

    /// Presses `key` in the shell as if it was typed, e.g. Enter after a snippet the user chose
    /// to run. Nothing happens while no shell runs.
    pub fn press_key(&mut self, key: &Key, mods: Modifiers, cx: &mut Context<Self>) {
        if !self.state.is_running() {
            return;
        }
        let bytes = self.model.lock().encode_key(key, mods);
        self.send_input(bytes, cx);
    }

    /// Starts the shell again after it ended or failed to start.
    pub fn reopen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(
            self.state,
            ShellState::Exited { .. } | ShellState::Failed { .. }
        ) {
            self.restart_shell(None, window, cx);
        }
    }
}
