//! The workspace's actions and their keys (ARCHITECTURE §7, "Клавиатура").
//!
//! In a focused terminal the keys a shell needs go to the shell: Ctrl+K, Ctrl+T, Ctrl+D and
//! every other Ctrl/Alt chord without Shift on Windows and Linux. Every app command has a chord
//! that also works there: Ctrl+Shift or Alt+Shift on Windows and Linux, Cmd on macOS. None of
//! them is taken by the terminal view (`moorline-ui-term`) or the panels (`moorline-ui-panels`).

use gpui::{Action, App, KeyBinding, KeyBindingContextPredicate, NoAction, actions};
use moorline_api::ids::{HostId, SnippetId};
use std::rc::Rc;

/// Key context of the workspace: its shortcuts work wherever focus is inside it.
pub const WORKSPACE_CONTEXT: &str = "Workspace";

actions!(
    moorline,
    [
        /// The palette: hosts, commands, snippets and pages.
        TogglePalette,
        /// Quick connect: the palette with hosts only.
        QuickConnect,
        /// A new pane right of the focused one.
        SplitRight,
        /// A new pane below the focused one.
        SplitDown,
        /// Closes the focused pane (the tab with its last pane).
        ClosePane,
        /// Cmd+W on macOS: closes the active tab.
        CloseTab,
        /// Ctrl+Tab: the next tab.
        NextTab,
        /// Ctrl+Shift+Tab: the previous tab.
        PreviousTab,
        /// The pane to the left.
        FocusLeft,
        /// The pane to the right.
        FocusRight,
        /// The pane above.
        FocusUp,
        /// The pane below.
        FocusDown,
        /// The next agent mode of the focused host ("no questions" asks first).
        NextAgentMode,
        /// The settings tab.
        OpenSettings,
        /// The settings tab at the agent rules (from the palette and the agent mode menus).
        OpenAgentSettings,
        /// A shell on this computer in a new tab.
        NewLocalTerminal,
        /// The left column open or folded to icons.
        ToggleSidebar,
        /// The right panel shown or hidden.
        ToggleContextPanel,
        /// Focus on the oldest waiting agent request.
        FocusApprovals,
        /// Locks the vault (the unlock screen covers the window).
        LockVault,
        /// The SFTP page.
        OpenSftp,
        /// The keys page.
        OpenKeys,
        /// The forwards page.
        OpenForwards,
        /// The snippets page.
        OpenSnippets,
        /// The known hosts page.
        OpenKnownHosts,
        /// The journal page.
        OpenJournal,
        /// A new host in the host editor.
        NewHost,
        /// The `~/.ssh/config` import.
        ImportSshConfig,
    ]
);

/// Ctrl/Cmd+1…9: a tab by position, 9 is the last tab.
#[derive(Debug, Clone, PartialEq, Action)]
#[action(namespace = moorline, no_json)]
pub struct ActivateTab {
    pub number: usize,
}

/// Opens a terminal to a saved host.
#[derive(Debug, Clone, PartialEq, Action)]
#[action(namespace = moorline, no_json)]
pub struct ConnectHost {
    pub host: HostId,
}

/// Types a snippet into the focused terminal (without Enter).
#[derive(Debug, Clone, PartialEq, Action)]
#[action(namespace = moorline, no_json)]
pub struct InsertSnippet {
    pub snippet: SnippetId,
}

/// One row of the key table: the keys on Windows and Linux, on macOS, and the action.
pub struct Shortcut {
    pub other: &'static str,
    pub macos: &'static str,
    pub action: fn() -> Box<dyn Action>,
}

/// Every app command and its chord; each one works in a focused terminal too.
pub const SHORTCUTS: &[Shortcut] = &[
    shortcut("ctrl-shift-k", "cmd-k", || Box::new(TogglePalette)),
    shortcut("ctrl-shift-t", "cmd-t", || Box::new(QuickConnect)),
    shortcut("alt-shift-t", "cmd-shift-t", || Box::new(NewLocalTerminal)),
    shortcut("ctrl-shift-d", "cmd-d", || Box::new(SplitRight)),
    shortcut("alt-shift-d", "cmd-shift-d", || Box::new(SplitDown)),
    shortcut("ctrl-shift-w", "cmd-shift-w", || Box::new(ClosePane)),
    shortcut("ctrl-tab", "ctrl-tab", || Box::new(NextTab)),
    shortcut("ctrl-shift-tab", "ctrl-shift-tab", || Box::new(PreviousTab)),
    shortcut("alt-shift-left", "cmd-alt-left", || Box::new(FocusLeft)),
    shortcut("alt-shift-right", "cmd-alt-right", || Box::new(FocusRight)),
    shortcut("alt-shift-up", "cmd-alt-up", || Box::new(FocusUp)),
    shortcut("alt-shift-down", "cmd-alt-down", || Box::new(FocusDown)),
    shortcut("ctrl-shift-a", "cmd-shift-a", || Box::new(NextAgentMode)),
    shortcut("ctrl-,", "cmd-,", || Box::new(OpenSettings)),
    shortcut("ctrl-shift-e", "cmd-shift-e", || Box::new(ToggleSidebar)),
    shortcut("ctrl-shift-r", "cmd-shift-r", || {
        Box::new(ToggleContextPanel)
    }),
    shortcut("ctrl-shift-y", "cmd-shift-y", || Box::new(FocusApprovals)),
    shortcut("ctrl-shift-l", "cmd-shift-l", || Box::new(LockVault)),
    shortcut("alt-shift-f", "cmd-alt-f", || Box::new(OpenSftp)),
    shortcut("alt-shift-k", "cmd-alt-k", || Box::new(OpenKeys)),
    shortcut("alt-shift-p", "cmd-alt-p", || Box::new(OpenForwards)),
    shortcut("alt-shift-s", "cmd-alt-s", || Box::new(OpenSnippets)),
    shortcut("alt-shift-h", "cmd-alt-h", || Box::new(OpenKnownHosts)),
    shortcut("alt-shift-j", "cmd-alt-j", || Box::new(OpenJournal)),
    shortcut("alt-shift-n", "cmd-alt-n", || Box::new(NewHost)),
    shortcut("alt-shift-i", "cmd-alt-i", || Box::new(ImportSshConfig)),
];

/// Outside a terminal the palette and quick connect also answer to Ctrl+K and Ctrl+T, as in
/// round 1; in a focused terminal these keys belong to the shell (kill-line, transpose).
const OUTSIDE_TERMINAL: &[Shortcut] = &[
    shortcut("ctrl-k", "", || Box::new(TogglePalette)),
    shortcut("ctrl-t", "", || Box::new(QuickConnect)),
];

const fn shortcut(
    other: &'static str,
    macos: &'static str,
    action: fn() -> Box<dyn Action>,
) -> Shortcut {
    Shortcut {
        other,
        macos,
        action,
    }
}

/// The keys of [`Shortcut`] on this OS (empty: none here).
pub fn keys_here(shortcut: &Shortcut) -> &'static str {
    if cfg!(target_os = "macos") {
        shortcut.macos
    } else {
        shortcut.other
    }
}

/// Binds the workspace keys: [`SHORTCUTS`], Ctrl/Cmd+1…9 for tabs, Cmd+W on macOS, and Ctrl+K
/// and Ctrl+T outside terminals (in a terminal they reach the shell).
pub fn bind_workspace_keys(cx: &mut App) {
    let mut bindings: Vec<KeyBinding> = SHORTCUTS
        .iter()
        .chain(OUTSIDE_TERMINAL)
        .filter(|shortcut| !keys_here(shortcut).is_empty())
        .filter_map(|shortcut| binding(keys_here(shortcut), (shortcut.action)(), cx))
        .collect();
    let tab_modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    for number in 1..=9 {
        let keys = format!("{tab_modifier}-{number}");
        bindings.extend(binding(&keys, Box::new(ActivateTab { number }), cx));
    }
    if cfg!(target_os = "macos") {
        // Ctrl+W is delete-word in a shell; Cmd+W is free on macOS.
        bindings.extend(binding("cmd-w", Box::new(CloseTab), cx));
    }
    for shortcut in OUTSIDE_TERMINAL {
        let keys = keys_here(shortcut);
        if !keys.is_empty() {
            bindings.push(KeyBinding::new(
                keys,
                NoAction,
                Some(moorline_ui_term::TERMINAL_CONTEXT),
            ));
        }
    }
    cx.bind_keys(bindings);
}

/// A binding in the workspace context.
fn binding(keys: &str, action: Box<dyn Action>, cx: &App) -> Option<KeyBinding> {
    let context = KeyBindingContextPredicate::parse(WORKSPACE_CONTEXT)
        .ok()
        .map(Rc::new);
    KeyBinding::load(keys, action, context, false, None, cx)
        .inspect_err(|error| tracing::error!(?error, keys, "invalid key binding"))
        .ok()
}

#[cfg(feature = "fake")]
actions!(
    moorline_demo,
    [
        /// Fake builds: two agent requests (one with a grant, one Dangerous) to see the feed.
        DemoAgentRequests,
    ]
);

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// Keys of the terminal view (`moorline-ui-term`) and the panels (`moorline-ui-panels`)
    /// on Windows/Linux and macOS: none of the app's chords may take them.
    const VIEW_KEYS: &[&str] = &[
        "ctrl-shift-c",
        "ctrl-shift-v",
        "ctrl-shift-f",
        "ctrl-shift-up",
        "ctrl-shift-down",
        "ctrl-shift-enter",
        "ctrl-shift-backspace",
        "ctrl-insert",
        "shift-insert",
        "cmd-c",
        "cmd-v",
        "cmd-a",
        "cmd-shift-f",
        "cmd-up",
        "cmd-down",
        "cmd-enter",
        "cmd-backspace",
        "ctrl-r",
        "ctrl-n",
        "ctrl-s",
        "ctrl-a",
        "ctrl-h",
        "cmd-r",
        "cmd-n",
        "cmd-s",
        "cmd-shift-.",
    ];

    #[test]
    fn every_chord_is_terminal_safe_and_taken_once() {
        let mut seen = HashSet::new();
        for shortcut in SHORTCUTS {
            for keys in [shortcut.other, shortcut.macos] {
                assert!(!VIEW_KEYS.contains(&keys), "{keys} belongs to a view");
            }
            assert!(
                seen.insert(("other", shortcut.other)),
                "{} twice",
                shortcut.other
            );
            assert!(
                seen.insert(("macos", shortcut.macos)),
                "{} twice",
                shortcut.macos
            );
            let other = shortcut.other;
            let shifted = other.contains("shift-")
                && (other.starts_with("ctrl-") || other.starts_with("alt-"));
            let free_in_shells = matches!(other, "ctrl-tab" | "ctrl-shift-tab" | "ctrl-,");
            assert!(
                shifted || free_in_shells,
                "{other}: a shell needs Ctrl/Alt chords without Shift"
            );
            assert!(shortcut.macos.contains("cmd-") || shortcut.macos.starts_with("ctrl-"));
        }
    }

    #[test]
    fn every_chord_parses() {
        for shortcut in SHORTCUTS.iter().chain(OUTSIDE_TERMINAL) {
            for keys in [shortcut.other, shortcut.macos] {
                if !keys.is_empty() {
                    assert!(gpui::Keystroke::parse(keys).is_ok(), "{keys}");
                }
            }
        }
    }
}
