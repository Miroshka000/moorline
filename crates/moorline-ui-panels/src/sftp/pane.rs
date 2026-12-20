//! One file pane: a location (this machine or a host), a folder, its files and a selection.

use super::copy_plan::{CopyTarget, DraggedFiles};
use super::listing::is_hidden;
use super::location::Location;
use super::pane_fs::PaneFs;
use super::selection::Selection;
use crate::common::{BusEvent, Choice, CoreRuntime, Notice, host_title, listen, sorted_hosts};
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, SharedString,
    Subscription, Task, UniformListScrollHandle, Window,
};
use gpui_component::IndexPath;
use gpui_component::input::{InputEvent, InputState};
use gpui_component::select::{SelectEvent, SelectState};
use moorline_api::core::Core;
use moorline_api::event::CoreEvent;
use moorline_api::model::Host;
use moorline_api::sftp::FileEntry;
use moorline_api::{KError, KResult};
use rust_i18n::t;
use std::collections::HashSet;

pub(super) type LocationSelect = SelectState<Vec<Choice<Location>>>;

/// What the pane asks of the panel around it.
#[derive(Debug, Clone)]
pub enum FilePaneEvent {
    /// Files were dropped on this pane or on one of its folders.
    Dropped {
        files: DraggedFiles,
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
    pub(super) location_select: Entity<LocationSelect>,
    pub(super) path_input: Entity<InputState>,
    pub(super) name_input: Entity<InputState>,
    pub(super) inline: Option<InlineEdit>,
    pub(super) confirm_delete: Option<Vec<FileEntry>>,
    pub(super) scroll: UniformListScrollHandle,
    /// Bumped on every navigation, so a slow listing never overwrites a newer one.
    generation: u64,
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
    pub fn new(
        core: Core,
        side: &'static str,
        location: Location,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let choices = location_choices(&[]);
        let selected = choices
            .iter()
            .position(|c| c.value == location)
            .map(IndexPath::new);
        let location_select = cx.new(|cx| SelectState::new(choices, selected, window, cx));
        let path_input = cx.new(|cx| InputState::new(window, cx));
        let name_input = cx.new(|cx| InputState::new(window, cx));
        let subscriptions = vec![
            cx.subscribe_in(&location_select, window, Self::on_location_chosen),
            cx.subscribe_in(
                &path_input,
                window,
                |this, input, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        let path = input.read(cx).value().trim().to_owned();
                        this.navigate(path, window, cx);
                    }
                },
            ),
            cx.subscribe_in(
                &name_input,
                window,
                |this, _, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        this.commit_inline(window, cx);
                    }
                },
            ),
        ];
        let bus = listen(
            &core,
            window,
            cx,
            |this: &mut Self, event, window, cx| match event {
                BusEvent::Core(CoreEvent::HostsChanged) | BusEvent::Resync => {
                    this.reload_hosts(window, cx)
                }
                BusEvent::Core(_) => {}
            },
        );
        let mut pane = Self {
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
            location_select,
            path_input,
            name_input,
            inline: None,
            confirm_delete: None,
            scroll: UniformListScrollHandle::new(),
            generation: 0,
            _subscriptions: subscriptions,
            _bus: bus,
        };
        pane.reload_hosts(window, cx);
        pane.open_home(window, cx);
        pane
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

    fn on_location_chosen(
        &mut self,
        _: &Entity<LocationSelect>,
        event: &SelectEvent<Vec<Choice<Location>>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let SelectEvent::Confirm(Some(location)) = event {
            self.set_location(*location, window, cx);
        }
    }

    fn reload_hosts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let hosts = self.core.hosts.clone();
        self.runtime.run_in(
            window,
            cx,
            async move { hosts.hosts().await },
            |this, result, window, cx| {
                // Without hosts (a locked vault) the pane still works on this machine.
                this.hosts = result.unwrap_or_default();
                let choices = location_choices(&this.hosts);
                let current = this.location;
                this.location_select.update(cx, |select, cx| {
                    select.set_items(choices, window, cx);
                    select.set_selected_value(&current, window, cx);
                });
                cx.notify();
            },
        );
    }

    /// Connects if needed, then lists the home folder.
    pub(super) fn open_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let core = self.core.clone();
        let location = self.location;
        let generation = self.next_generation();
        self.loading = true;
        self.runtime.run_in(
            window,
            cx,
            async move {
                let fs = PaneFs::open(&core, location).await?;
                let home = fs.home().await?;
                let entries = fs.list(home.clone()).await?;
                Ok((fs, home, entries))
            },
            move |this, result: KResult<(PaneFs, String, Vec<FileEntry>)>, window, cx| {
                if generation != this.generation {
                    return;
                }
                this.loading = false;
                match result {
                    Ok((fs, home, entries)) => {
                        this.fs = Some(fs);
                        this.show(home, entries, window, cx);
                    }
                    Err(error) => this.notice = Some(Notice::error(&error)),
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    /// Lists `path`, reconnecting once if the session dropped.
    pub(super) fn load(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(fs) = self.fs.clone() else {
            self.open_home(window, cx);
            return;
        };
        let core = self.core.clone();
        let location = self.location;
        let generation = self.next_generation();
        self.loading = true;
        self.runtime.run_in(
            window,
            cx,
            async move {
                match fs.list(path.clone()).await {
                    Err(KError::Disconnected) => {
                        let fs = PaneFs::open(&core, location).await?;
                        let entries = fs.list(path.clone()).await?;
                        Ok((Some(fs), path, entries))
                    }
                    listed => Ok((None, path, listed?)),
                }
            },
            move |this, result: KResult<(Option<PaneFs>, String, Vec<FileEntry>)>, window, cx| {
                if generation != this.generation {
                    return;
                }
                this.loading = false;
                match result {
                    Ok((reopened, path, entries)) => {
                        if let Some(fs) = reopened {
                            this.fs = Some(fs);
                        }
                        this.show(path, entries, window, cx);
                    }
                    Err(error) => this.notice = Some(Notice::error(&error)),
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    fn next_generation(&mut self) -> u64 {
        self.generation += 1;
        self.generation
    }

    fn show(
        &mut self,
        path: String,
        entries: Vec<FileEntry>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let same_folder = path == self.path;
        let cursor_name = self
            .selection
            .cursor()
            .and_then(|index| self.entry(index))
            .map(|entry| entry.name.clone());
        self.path = path;
        self.entries = entries;
        self.notice = None;
        self.update_visible();
        self.selection.clear();
        if let Some(name) = cursor_name.filter(|_| same_folder)
            && let Some(index) = self.visible_index_of(&name)
        {
            self.selection.click(index, false, false);
        }
        let path = self.path.clone();
        self.path_input
            .update(cx, |input, cx| input.set_value(path, window, cx));
    }

    pub(super) fn update_visible(&mut self) {
        self.visible = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| self.show_hidden || !is_hidden(entry))
            .map(|(index, _)| index)
            .collect();
    }

    /// The entry at visible row `index`.
    pub(super) fn entry(&self, index: usize) -> Option<&FileEntry> {
        self.visible.get(index).and_then(|i| self.entries.get(*i))
    }

    fn visible_index_of(&self, name: &str) -> Option<usize> {
        (0..self.visible.len()).find(|i| self.entry(*i).is_some_and(|e| e.name == name))
    }
}

/// "This computer" first, then the hosts by label.
fn location_choices(hosts: &[Host]) -> Vec<Choice<Location>> {
    let this_computer = SharedString::from(t!("sftp.this_computer").into_owned());
    let mut choices = vec![Choice::new(Location::Local, this_computer)];
    choices.extend(
        sorted_hosts(hosts)
            .into_iter()
            .map(|host| Choice::new(Location::Remote(host.id), host_title(host))),
    );
    choices
}
