//! The workspace's actions; their keys are in [`super::key_table`].

use gpui::{Action, actions};
use moorline_api::ids::{HostId, SnippetId};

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

#[cfg(feature = "fake")]
actions!(
    moorline_demo,
    [
        /// Fake builds: two agent requests (one with a grant, one Dangerous) to see the feed.
        DemoAgentRequests,
    ]
);
