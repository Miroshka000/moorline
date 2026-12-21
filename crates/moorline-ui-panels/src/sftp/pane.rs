//! One file pane: a location (this machine or a host), a folder, its files and a selection.

use super::copy_plan::{CopyTarget, DraggedFiles};
use super::location::Location;
use super::pane_fs::PaneFs;
use super::selection::Selection;
use crate::common::{Choice, CoreRuntime, Notice};
use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, Subscription, Task,
    UniformListScrollHandle, Window,
};
use gpui_component::input::InputState;
use gpui_component::select::{SearchableVec, SelectState};
use moorline_api::core::Core;
use moorline_api::model::Host;
use moorline_api::sftp::FileEntry;
use std::collections::HashSet;

/// The location dropdown; typing part of a label filters the hosts.
pub(super) type LocationSelect = SelectState<SearchableVec<Choice<Location>>>;

/// What the pane asks of the panel around it.
#[derive(Debug, Clone)]
pub enum FilePaneEvent {
    /// Files were dropped on this pane or on one of its folders.
    Dropped {
        /// What was dropped, and from where.
        files: DraggedFiles,
        /// This pane's location and the folder dropped on.
        target: CopyTarget,
    },
    /// F5: copy the selection to the other pane.
    CopyToOther(DraggedFiles),
}

/// The inline name field above the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum InlineEdit {
    NewFolder,
    Rename { from: String },
}

/// One side of the SFTP panel.
pub struct FilePane {
    pub(super) core: Core,
    pub(super) runtime: CoreRuntime,
    pub(super) focus: FocusHandle,
    /// `left` or `right`, to keep element ids apart.
    pub(super) side: &'static str,
    pub(super) location: Location,
    pub(super) path: String,
    pub(super) entries: Vec<FileEntry>,
    /// Indices into `entries` that are shown (dot files may be hidden).
    pub(super) visible: Vec<usize>,
    pub(super) show_hidden: bool,
    pub(super) selection: Selection,
    pub(super) fs: Option<PaneFs>,
    pub(super) loading: bool,
    pub(super) notice: Option<Notice>,
    pub(super) hosts: Vec<Host>,
    /// Why the host list could not be read (a locked vault): the pane still works here.
    pub(super) hosts_notice: Option<Notice>,
    pub(super) location_select: Entity<LocationSelect>,
    pub(super) path_input: Entity<InputState>,
    pub(super) name_input: Entity<InputState>,
    pub(super) inline: Option<InlineEdit>,
    pub(super) confirm_delete: Option<Vec<FileEntry>>,
    pub(super) scroll: UniformListScrollHandle,
    /// Bumped on every navigation, so a slow listing never overwrites a newer one.
    pub(super) generation: u64,
    _subscriptions: Vec<Subscription>,
    _bus: Task<()>,
}

impl EventEmitter<FilePaneEvent> for FilePane {}

impl Focusable for FilePane {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl FilePane {
    /// A pane on `location`, opened in its home folder; `side` keeps element ids apart.
    pub fn new(
        core: Core,
        side: &'static str,
        location: Location,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut pane = Self::idle(core, side, location, window, cx);
        pane.reload_hosts(window, cx);
        pane.open_home(window, cx);
        pane
    }

    /// The pane with its controls wired, before anything is read.
    fn idle(
        core: Core,
        side: &'static str,
        location: Location,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (controls, subscriptions) = Self::controls(location, window, cx);
        let (location_select, path_input, name_input) = controls;
        let bus = Self::follow_hosts(&core, window, cx);
        Self {
            core,
            runtime: CoreRuntime::current(),
            focus: cx.focus_handle(),
            side,
            location,
            path: String::new(),
            entries: Vec::new(),
            visible: Vec::new(),
            show_hidden: true,
            selection: Selection::default(),
            fs: None,
            loading: false,
            notice: None,
            hosts: Vec::new(),
            hosts_notice: None,
            location_select,
            path_input,
            name_input,
            inline: None,
            confirm_delete: None,
            scroll: UniformListScrollHandle::new(),
            generation: 0,
            _subscriptions: subscriptions,
            _bus: bus,
        }
    }

    /// Shows `location`, starting in its home folder.
    pub fn set_location(
        &mut self,
        location: Location,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if location == self.location && self.fs.is_some() {
            return;
        }
        self.location = location;
        self.fs = None;
        self.entries.clear();
        self.visible.clear();
        self.selection.clear();
        self.location_select.update(cx, |select, cx| {
            select.set_selected_value(&location, window, cx)
        });
        self.open_home(window, cx);
    }

    /// The names in `dir` when the pane shows that folder of `location`.
    pub fn names_in(&self, location: Location, dir: &str) -> Option<HashSet<String>> {
        (self.location == location && self.path == dir && !self.loading)
            .then(|| self.entries.iter().map(|e| e.name.clone()).collect())
    }

    /// Reloads the folder if the pane shows `dir` of `location`.
    pub fn refresh_if_showing(
        &mut self,
        location: Location,
        dir: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.location == location && self.path == dir {
            self.load(self.path.clone(), window, cx);
        }
    }

    /// The pane's location and folder.
    pub fn target(&self) -> CopyTarget {
        CopyTarget {
            to: self.location,
            dir: self.path.clone(),
        }
    }
}
