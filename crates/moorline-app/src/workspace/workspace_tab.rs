use crate::hosts::HostDirectory;
use crate::layout::{PaneGrid, PaneId};
use crate::sections::Section;
use crate::settings_ui::SettingsView;
use crate::terminal::shell_line;
use gpui::{AnyView, App, Entity, FocusHandle, Focusable, Hsla, Render};
use gpui_component::ActiveTheme as _;
use moorline_api::ids::HostId;
use moorline_ui_panels::look::{LineState, host_color};
use moorline_ui_term::{TerminalSource, TerminalView};
use rust_i18n::t;
use std::collections::HashMap;
use std::rc::Rc;

/// What a page tab shows; one tab per kind (a host's editor per host).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageKind {
    Section(Section),
    /// The host editor: a saved host, or `None` for a new one.
    HostEditor(Option<HostId>),
    /// The `~/.ssh/config` import.
    Import,
}

/// A page on a tab: a panel of `moorline-ui-panels` or one of the app's own.
#[derive(Clone)]
pub struct Page {
    pub kind: PageKind,
    pub view: AnyView,
    focus: Rc<dyn Fn(&App) -> FocusHandle>,
}

impl Page {
    /// `view` on a tab of `kind`; the keyboard goes where the view says.
    pub fn new<V: Render + Focusable>(kind: PageKind, view: Entity<V>) -> Self {
        let focused = view.clone();
        Self {
            kind,
            view: view.into(),
            focus: Rc::new(move |cx| focused.read(cx).focus_handle(cx)),
        }
    }

    /// The view as its own type, e.g. the SFTP panel to point it at a host.
    pub fn downcast<V: 'static>(&self) -> Option<Entity<V>> {
        self.view.clone().downcast::<V>().ok()
    }
}

/// What a pane shows.
#[derive(Clone)]
pub enum PaneContent {
    Terminal(Entity<TerminalView>),
    Settings(Entity<SettingsView>),
    Page(Page),
}

impl PaneContent {
    /// The pane's view, to draw it.
    pub fn view(&self) -> AnyView {
        match self {
            Self::Terminal(terminal) => terminal.clone().into(),
            Self::Settings(settings) => settings.clone().into(),
            Self::Page(page) => page.view.clone(),
        }
    }

    /// Where the keyboard goes when the pane is focused.
    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        match self {
            Self::Terminal(terminal) => terminal.focus_handle(cx),
            Self::Settings(settings) => settings.focus_handle(cx),
            Self::Page(page) => (page.focus)(cx),
        }
    }

    /// The terminal, when the pane shows one.
    pub fn terminal(&self) -> Option<&Entity<TerminalView>> {
        match self {
            Self::Terminal(terminal) => Some(terminal),
            Self::Settings(_) | Self::Page(_) => None,
        }
    }

    /// The page, when the pane shows one.
    pub fn page(&self) -> Option<&Page> {
        match self {
            Self::Page(page) => Some(page),
            Self::Terminal(_) | Self::Settings(_) => None,
        }
    }
}

/// One tab: a grid of panes (terminals split; settings and pages fill the tab alone).
pub struct WorkspaceTab {
    /// The pane the tab was opened with: a tab keeps it as its id for as long as it lives.
    id: PaneId,
    /// Where the panes are and which one has focus.
    pub grid: PaneGrid,
    /// What each pane of the grid shows.
    pub panes: HashMap<PaneId, PaneContent>,
}

impl WorkspaceTab {
    /// A tab with one pane.
    pub fn new(pane: PaneId, content: PaneContent) -> Self {
        Self {
            id: pane,
            grid: PaneGrid::new(pane),
            panes: HashMap::from([(pane, content)]),
        }
    }

    /// What tells this tab from every other of the window.
    pub fn id(&self) -> PaneId {
        self.id
    }

    /// What the focused pane shows.
    pub fn focused(&self) -> Option<&PaneContent> {
        self.panes.get(&self.grid.focused())
    }

    /// The settings tab (its only pane shows the settings).
    pub fn is_settings(&self) -> bool {
        matches!(self.focused(), Some(PaneContent::Settings(_)))
    }

    /// The kind of the page this tab shows, if it shows one.
    pub fn page_kind(&self) -> Option<PageKind> {
        self.focused().and_then(PaneContent::page).map(|p| p.kind)
    }

    /// The host of the focused pane, if it is a terminal on a saved host.
    pub fn host(&self, cx: &App) -> Option<HostId> {
        match self.focused()?.terminal()?.read(cx).source() {
            TerminalSource::Host(host) => Some(*host),
            TerminalSource::Local { .. } => None,
        }
    }

    /// Whether `terminal` is one of this tab's panes.
    pub fn holds(&self, terminal: &Entity<TerminalView>) -> bool {
        self.panes
            .values()
            .any(|content| content.terminal() == Some(terminal))
    }
}

/// What the tab strip and the line along the terminal show for a tab.
#[derive(Debug, Clone, PartialEq)]
pub struct TabInfo {
    pub title: String,
    /// The line of a terminal: its host's color and its session's state. Pages have none.
    pub line: Option<(Hsla, LineState)>,
}

impl TabInfo {
    /// What the strip shows for `tab`.
    pub fn of(tab: &WorkspaceTab, directory: &HostDirectory, cx: &App) -> Self {
        let title = match tab.focused() {
            Some(PaneContent::Terminal(terminal)) => {
                return Self::of_terminal(terminal, directory, cx);
            }
            Some(PaneContent::Page(found)) => page_title(found.kind, directory),
            Some(PaneContent::Settings(_)) | None => t!("tabs.settings").into_owned(),
        };
        Self { title, line: None }
    }

    /// The same for one terminal: its own line stands next to it in a split.
    pub fn of_terminal(
        terminal: &Entity<TerminalView>,
        directory: &HostDirectory,
        cx: &App,
    ) -> Self {
        let view = terminal.read(cx);
        let line = shell_line(view.state());
        let quiet = cx.theme().muted_foreground;
        let TerminalSource::Host(id) = view.source() else {
            return Self {
                title: t!("tabs.local").into_owned(),
                line: Some((quiet, line)),
            };
        };
        let host = directory.host(*id);
        Self {
            title: host.map_or_else(|| t!("tabs.host").into_owned(), |host| host.label.clone()),
            line: Some((host.map_or(quiet, |host| host_color(host, cx)), line)),
        }
    }
}

/// The title of a page's tab.
pub fn page_title(kind: PageKind, directory: &HostDirectory) -> String {
    match kind {
        PageKind::Section(section) => section.title(),
        PageKind::HostEditor(None) => t!("tabs.new_host").into_owned(),
        PageKind::HostEditor(Some(id)) => directory.host(id).map_or_else(
            || t!("tabs.host").into_owned(),
            |host| t!("tabs.edit_host", host = host.label).into_owned(),
        ),
        PageKind::Import => t!("tabs.import").into_owned(),
    }
}
