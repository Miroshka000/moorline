//! The keys of the workspace's actions (ARCHITECTURE §7, "Клавиатура").
//!
//! In a focused terminal the keys a shell needs go to the shell: Ctrl+K, Ctrl+T, Ctrl+D and
//! every other Ctrl/Alt chord without Shift on Windows and Linux. Every app command has a chord
//! that also works there: Ctrl+Shift or Alt+Shift on Windows and Linux, Cmd on macOS. None of
//! them is taken by the terminal view (`moorline-ui-term`) or the panels (`moorline-ui-panels`).

use super::*;
use gpui::{Action, App, KeyBinding, KeyBindingContextPredicate, NoAction};
use std::rc::Rc;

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_chord_is_terminal_safe_and_taken_once() {
        let mut seen = HashSet::new();
        for shortcut in SHORTCUTS {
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

    /// The chords the terminal view and the panels bind on this OS, read from their own
    /// `init`, so a key added there shows up here without a copy to keep in step.
    fn view_chords(cx: &mut gpui::TestAppContext) -> Vec<gpui::Keystroke> {
        cx.update(|cx| {
            moorline_ui_term::init(cx);
            moorline_ui_panels::init(cx);
            let keymap = cx.key_bindings();
            let keymap = keymap.borrow();
            keymap
                .bindings()
                .flat_map(|binding| binding.keystrokes().iter())
                .map(|keystroke| keystroke.inner().clone())
                .collect()
        })
    }

    #[gpui::test]
    fn no_app_chord_is_taken_by_a_view(cx: &mut gpui::TestAppContext) {
        let views = view_chords(cx);
        assert!(!views.is_empty(), "the views bind their keys");
        for shortcut in SHORTCUTS.iter().chain(OUTSIDE_TERMINAL) {
            let keys = keys_here(shortcut);
            if keys.is_empty() {
                continue;
            }
            let ours = gpui::Keystroke::parse(keys).expect("the chord parses");
            let taken = views
                .iter()
                .any(|view| view.modifiers == ours.modifiers && view.key == ours.key);
            assert!(!taken, "{keys} belongs to the terminal view or a panel");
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
