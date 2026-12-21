//! Keyboard actions of the panels and their default keys: call [`init`] once at startup.

use gpui::{App, KeyBinding, actions};

/// Key context of every panel's root: panel-wide shortcuts.
pub(crate) const PANEL: &str = "MoorlinePanel";
/// Key context of a focused list: arrows move the cursor, Enter opens, Delete deletes.
pub(crate) const LIST: &str = "MoorlineList";
/// Key context of a focused file pane (inside [`LIST`]): file-manager keys.
pub(crate) const FILE_PANE: &str = "MoorlineFilePane";
/// What a file pane declares: it is a list and a file pane at once.
pub(crate) const FILE_PANE_CONTEXT: &str = "MoorlineList MoorlineFilePane";

actions!(
    moorline_panels,
    [
        /// Reload what the panel shows.
        Refresh,
        /// Start a new item (host, key, forward, snippet).
        NewItem,
        /// Save the open form.
        Save,
        /// Close the open form or question.
        Cancel,
        /// Delete the selected item (asks first).
        Delete,
        /// Rename the selected file.
        Rename,
        /// Open the selected item (folder, logs, snippet).
        Open,
        /// Go to the parent folder.
        GoUp,
        /// Copy the selected files to the other pane.
        CopyToOtherPane,
        /// Create a folder.
        NewFolder,
        SelectPrevious,
        SelectNext,
        ExtendPrevious,
        ExtendNext,
        SelectAll,
        /// Show or hide dot files.
        ToggleHidden,
        /// Paste the filled snippet and press Enter.
        RunSnippet,
    ]
);

/// `cmd-` on macOS, `ctrl-` elsewhere.
fn primary(mac: &'static str, other: &'static str) -> &'static str {
    if cfg!(target_os = "macos") {
        mac
    } else {
        other
    }
}

/// Binds the panels' keys. Bindings only fire inside a panel (key contexts above).
pub fn init(cx: &mut App) {
    crate::look::start_scene_clock(cx);
    cx.bind_keys([
        KeyBinding::new(primary("cmd-r", "ctrl-r"), Refresh, Some(PANEL)),
        KeyBinding::new(primary("cmd-n", "ctrl-n"), NewItem, Some(PANEL)),
        KeyBinding::new(primary("cmd-s", "ctrl-s"), Save, Some(PANEL)),
        KeyBinding::new("escape", Cancel, Some(PANEL)),
        KeyBinding::new("up", SelectPrevious, Some(LIST)),
        KeyBinding::new("down", SelectNext, Some(LIST)),
        KeyBinding::new("enter", Open, Some(LIST)),
        KeyBinding::new("delete", Delete, Some(LIST)),
        KeyBinding::new(primary("cmd-enter", "ctrl-enter"), RunSnippet, Some(LIST)),
        KeyBinding::new("shift-up", ExtendPrevious, Some(FILE_PANE)),
        KeyBinding::new("shift-down", ExtendNext, Some(FILE_PANE)),
        KeyBinding::new("backspace", GoUp, Some(FILE_PANE)),
        KeyBinding::new("f2", Rename, Some(FILE_PANE)),
        KeyBinding::new("f5", CopyToOtherPane, Some(FILE_PANE)),
        KeyBinding::new("f7", NewFolder, Some(FILE_PANE)),
        KeyBinding::new("f8", Delete, Some(FILE_PANE)),
        KeyBinding::new(primary("cmd-a", "ctrl-a"), SelectAll, Some(FILE_PANE)),
        KeyBinding::new(
            primary("cmd-shift-.", "ctrl-h"),
            ToggleHidden,
            Some(FILE_PANE),
        ),
    ]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_pane_is_also_a_list() {
        assert_eq!(FILE_PANE_CONTEXT, format!("{LIST} {FILE_PANE}"));
    }
}
