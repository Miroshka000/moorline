use gpui::{Action, App, KeyBinding, KeyBindingContextPredicate, actions};
use moorline_api::ids::{HostId, SnippetId};
use std::rc::Rc;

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
        /// Ctrl/Cmd+Shift+W: closes the focused pane (the tab with its last pane).
        ClosePane,
        /// Cmd+W on macOS: closes the active tab.
        CloseTab,
        /// Ctrl+Tab: the next tab.
        NextTab,
        /// Ctrl+Shift+Tab: the previous tab.
        PreviousTab,
        /// Alt+Left: the pane to the left.
        FocusLeft,
        /// Alt+Right: the pane to the right.
        FocusRight,
        /// Alt+Up: the pane above.
        FocusUp,
        /// Alt+Down: the pane below.
        FocusDown,
        /// Ctrl/Cmd+Shift+A: the next agent mode of the focused host ("no questions" asks first).
        NextAgentMode,
        /// Ctrl/Cmd+,: the settings tab.
        OpenSettings,
        /// The settings tab at the agent rules (from the palette and the agent mode menus).
        OpenAgentSettings,
        /// Ctrl/Cmd+Shift+T: a shell on this computer in a new tab.
        NewLocalTerminal,
        /// Ctrl/Cmd+Shift+E: the host column open or folded to icons.
        ToggleSidebar,
        /// Ctrl/Cmd+Shift+R: the right panel shown or hidden.
        ToggleContextPanel,
        /// Ctrl/Cmd+Shift+Y: focus on the oldest waiting agent request.
        FocusApprovals,
        /// Ctrl/Cmd+Shift+L: locks the vault (the unlock screen covers the window).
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
    let mut bindings: Vec<(&str, Box<dyn Action>)> = vec![
        ("secondary-k", Box::new(TogglePalette)),
        ("secondary-t", Box::new(QuickConnect)),
        ("secondary-d", Box::new(SplitRight)),
        ("secondary-shift-d", Box::new(SplitDown)),
        ("secondary-shift-w", Box::new(ClosePane)),
        ("ctrl-tab", Box::new(NextTab)),
        ("ctrl-shift-tab", Box::new(PreviousTab)),
        ("alt-left", Box::new(FocusLeft)),
        ("alt-right", Box::new(FocusRight)),
        ("alt-up", Box::new(FocusUp)),
        ("alt-down", Box::new(FocusDown)),
        ("secondary-shift-a", Box::new(NextAgentMode)),
        ("secondary-,", Box::new(OpenSettings)),
        ("secondary-shift-t", Box::new(NewLocalTerminal)),
        ("secondary-shift-e", Box::new(ToggleSidebar)),
        ("secondary-shift-r", Box::new(ToggleContextPanel)),
        ("secondary-shift-y", Box::new(FocusApprovals)),
        ("secondary-shift-l", Box::new(LockVault)),
    ];
    if cfg!(target_os = "macos") {
        // Ctrl+W is delete-word in a shell; Cmd+W is free on macOS.
        bindings.push(("cmd-w", Box::new(CloseTab)));
    }
    for (index, keys) in TAB_NUMBER_KEYS.iter().enumerate() {
        bindings.push((keys, Box::new(ActivateTab { number: index + 1 })));
    }
    let loaded: Vec<KeyBinding> = bindings
        .into_iter()
        .filter_map(|(keys, action)| workspace_binding(keys, action, cx))
        .collect();
    cx.bind_keys(loaded);
}

/// A binding in the workspace context, `secondary-` resolved for this OS.
fn workspace_binding(keys: &str, action: Box<dyn Action>, cx: &App) -> Option<KeyBinding> {
    let context = KeyBindingContextPredicate::parse(WORKSPACE_CONTEXT)
        .ok()
        .map(Rc::new);
    KeyBinding::load(keys, action, context, false, None, cx)
        .inspect_err(|error| tracing::error!(?error, keys, "invalid key binding"))
        .ok()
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

#[cfg(feature = "fake")]
actions!(
    moorline_demo,
    [
        /// Fake builds: two agent requests (one with a grant, one Dangerous) to see the feed.
        DemoAgentRequests,
    ]
);
