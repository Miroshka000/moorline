use gpui::{Action, App, KeyBinding, actions};
use moorline_api::ids::{HostId, SnippetId};

/// Key context of the workspace: its shortcuts work wherever focus is inside it.
pub const WORKSPACE_CONTEXT: &str = "Workspace";

actions!(
    moorline,
    [
        /// Ctrl/Cmd+K: hosts, commands, snippets and actions.
        TogglePalette,
        /// Ctrl/Cmd+T: the palette with hosts only.
        QuickConnect,
        /// Ctrl/Cmd+D: a new pane right of the focused one.
        SplitRight,
        /// Ctrl/Cmd+Shift+D: a new pane below the focused one.
        SplitDown,
        ClosePane,
        CloseTab,
        NextTab,
        PreviousTab,
        FocusLeft,
        FocusRight,
        FocusUp,
        FocusDown,
        /// Ctrl/Cmd+Shift+A: the next agent mode of the focused host ("no questions" asks first).
        NextAgentMode,
        OpenSettings,
        NewLocalTerminal,
        ToggleSidebar,
        ToggleContextPanel,
        /// Moves focus to the oldest waiting agent request.
        FocusApprovals,
        LockVault,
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

/// The workspace shortcuts. Those of ARCHITECTURE §7 as written (`secondary` is Cmd on macOS,
/// Ctrl elsewhere); the rest use Ctrl/Cmd+Shift, which shells leave alone.
pub fn bind_workspace_keys(cx: &mut App) {
    let context = Some(WORKSPACE_CONTEXT);
    let mut bindings = vec![
        KeyBinding::new("secondary-k", TogglePalette, context),
        KeyBinding::new("secondary-t", QuickConnect, context),
        KeyBinding::new("secondary-d", SplitRight, context),
        KeyBinding::new("secondary-shift-d", SplitDown, context),
        KeyBinding::new("secondary-shift-w", ClosePane, context),
        KeyBinding::new("ctrl-tab", NextTab, context),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, context),
        KeyBinding::new("alt-left", FocusLeft, context),
        KeyBinding::new("alt-right", FocusRight, context),
        KeyBinding::new("alt-up", FocusUp, context),
        KeyBinding::new("alt-down", FocusDown, context),
        KeyBinding::new("secondary-shift-a", NextAgentMode, context),
        KeyBinding::new("secondary-,", OpenSettings, context),
        KeyBinding::new("secondary-shift-t", NewLocalTerminal, context),
        KeyBinding::new("secondary-shift-e", ToggleSidebar, context),
        KeyBinding::new("secondary-shift-r", ToggleContextPanel, context),
        KeyBinding::new("secondary-shift-y", FocusApprovals, context),
        KeyBinding::new("secondary-shift-l", LockVault, context),
    ];
    if cfg!(target_os = "macos") {
        // Ctrl+W is delete-word in a shell; Cmd+W is free on macOS.
        bindings.push(KeyBinding::new("cmd-w", CloseTab, context));
    }
    for (index, keys) in TAB_NUMBER_KEYS.iter().enumerate() {
        bindings.push(KeyBinding::new(keys, ActivateTab { number: index + 1 }, context));
    }
    cx.bind_keys(bindings);
}

const TAB_NUMBER_KEYS: [&str; 9] = [
    "secondary-1",
    "secondary-2",
    "secondary-3",
    "secondary-4",
    "secondary-5",
    "secondary-6",
    "secondary-7",
    "secondary-8",
    "secondary-9",
];
