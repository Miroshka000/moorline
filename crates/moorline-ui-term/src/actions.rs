//! Terminal actions and their default key bindings. They are scoped to [`TERMINAL_CONTEXT`]
//! (a focused grid) or, for answering a question, [`TERMINAL_VIEW_CONTEXT`]; app-wide shortcuts
//! (tabs, splits, palette) stay with the app. The answer chords reach the shell as usual while
//! no question is open.

use gpui::{App, KeyBinding, NoAction, actions};

/// Key context of a focused terminal grid.
pub const TERMINAL_CONTEXT: &str = "Terminal";
/// Key context of the whole view: the grid and what floats over it (questions, search).
pub const TERMINAL_VIEW_CONTEXT: &str = "TerminalView";

actions!(
    moorline_terminal,
    [
        /// Copy the selection to the clipboard.
        Copy,
        /// Paste the clipboard into the shell (multi-line text asks first without bracketed paste).
        Paste,
        /// Select the whole scrollback and screen.
        SelectAll,
        /// Open the search bar.
        Find,
        /// Scroll the scrollback one line up.
        ScrollLineUp,
        /// Scroll the scrollback one line down.
        ScrollLineDown,
        /// Scroll the scrollback one page up.
        ScrollPageUp,
        /// Scroll the scrollback one page down.
        ScrollPageDown,
        /// Scroll to the oldest line of the scrollback.
        ScrollToTop,
        /// Scroll back to the live screen.
        ScrollToBottom,
        /// Accept the question shown over the terminal (paste, link, clipboard write).
        ConfirmPrompt,
        /// Decline the question shown over the terminal (paste, link, clipboard write).
        DismissPrompt,
    ]
);

/// Default bindings: Cmd on macOS; Ctrl+Shift elsewhere, so Ctrl+C, Ctrl+V and the like keep
/// reaching the shell. Keys the window binds for itself (gpui-component's Root moves focus on
/// Tab and copies UI text on Ctrl+C) are unbound inside the terminal: the shell gets them.
pub(crate) fn bind_keys(cx: &mut App) {
    let context = Some(TERMINAL_CONTEXT);
    let view = Some(TERMINAL_VIEW_CONTEXT);
    let mut bindings = vec![
        KeyBinding::new("tab", NoAction, context),
        KeyBinding::new("shift-tab", NoAction, context),
        KeyBinding::new("shift-insert", Paste, context),
        KeyBinding::new("ctrl-insert", Copy, context),
        KeyBinding::new("shift-pageup", ScrollPageUp, context),
        KeyBinding::new("shift-pagedown", ScrollPageDown, context),
        KeyBinding::new("shift-home", ScrollToTop, context),
        KeyBinding::new("shift-end", ScrollToBottom, context),
    ];
    if cfg!(target_os = "macos") {
        bindings.extend([
            KeyBinding::new("cmd-c", Copy, context),
            KeyBinding::new("cmd-v", Paste, context),
            KeyBinding::new("cmd-a", SelectAll, context),
            KeyBinding::new("cmd-shift-f", Find, context),
            KeyBinding::new("cmd-up", ScrollLineUp, context),
            KeyBinding::new("cmd-down", ScrollLineDown, context),
            KeyBinding::new("cmd-enter", ConfirmPrompt, view),
            KeyBinding::new("cmd-backspace", DismissPrompt, view),
        ]);
    } else {
        bindings.extend([
            KeyBinding::new("ctrl-c", NoAction, context),
            KeyBinding::new("ctrl-shift-c", Copy, context),
            KeyBinding::new("ctrl-shift-v", Paste, context),
            KeyBinding::new("ctrl-shift-f", Find, context),
            KeyBinding::new("ctrl-shift-up", ScrollLineUp, context),
            KeyBinding::new("ctrl-shift-down", ScrollLineDown, context),
            KeyBinding::new("ctrl-shift-enter", ConfirmPrompt, view),
            KeyBinding::new("ctrl-shift-backspace", DismissPrompt, view),
        ]);
    }
    cx.bind_keys(bindings);
}
