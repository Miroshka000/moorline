//! The docker panel: containers, images and logs of one host, over SSH `exec`.

use super::command;
use super::exec::checked;
use super::parse::{self, image_reference};
use crate::actions::{Cancel, Delete, LIST, Open, PANEL, Refresh, SelectNext, SelectPrevious};
use crate::common::{CoreRuntime, Notice, step_cursor};
use gpui::{
    AppContext as _, Context, Div, Entity, FocusHandle, InteractiveElement as _, Stateful, Window,
};
use gpui_component::input::InputState;
use moorline_api::KError;
use moorline_api::agent::{Container, ContainerAction, DockerImage};
use moorline_api::core::Core;
use moorline_api::ids::HostId;
use moorline_api::ssh::SessionLease;
use rust_i18n::t;

/// Listing and actions; pulling an image may take much longer.
pub(super) const QUICK_TIMEOUT_SECS: u64 = 30;
pub(super) const PULL_TIMEOUT_SECS: u64 = 600;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DockerTab {
    Containers,
    Images,
}

/// A destructive step waiting for "are you sure".
#[derive(Debug, Clone)]
pub(super) enum Danger {
    Container {
        name: String,
        action: ContainerAction,
    },
    RemoveImage(String),
}

/// What the logs pane shows.
pub(super) struct Logs {
    pub container: String,
    pub text: String,
    pub loading: bool,
}

/// Docker on one host: containers (start, stop, restart, pause, remove, logs) and images
/// (pull, remove). Each list is one `docker … --format '{{json .}}'` call.
pub struct DockerPanel {
    pub(super) core: Core,
    pub(super) runtime: CoreRuntime,
    pub(super) focus: FocusHandle,
    pub(super) list_focus: FocusHandle,
    pub(super) host: HostId,
    pub(super) host_label: String,
    pub(super) session: Option<SessionLease>,
    pub(super) tab: DockerTab,
    pub(super) containers: Vec<Container>,
    pub(super) images: Vec<DockerImage>,
    pub(super) cursor: Option<usize>,
    pub(super) loading: bool,
    /// The host has no `docker` command.
    pub(super) missing: bool,
    pub(super) logs: Option<Logs>,
    pub(super) danger: Option<Danger>,
    pub(super) pull_input: Entity<InputState>,
    pub(super) notice: Option<Notice>,
}

impl DockerPanel {
    /// Docker of `host`: connects (sharing the host's session) and lists containers and images.
    pub fn new(core: Core, host: HostId, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let pull_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t!("docker.pull_placeholder").into_owned())
        });
        let mut panel = Self {
            core,
            runtime: CoreRuntime::current(),
            focus: cx.focus_handle(),
            list_focus: cx.focus_handle(),
            host,
            host_label: String::new(),
            session: None,
            tab: DockerTab::Containers,
            containers: Vec::new(),
            images: Vec::new(),
            cursor: None,
            loading: false,
            missing: false,
            logs: None,
            danger: None,
            pull_input,
            notice: None,
        };
        let hosts = panel.core.hosts.clone();
        panel.runtime.run(
            cx,
            async move { hosts.host(host).await },
            |this, result, cx| {
                if let Ok(host) = result {
                    this.host_label = host.label;
                    cx.notify();
                }
            },
        );
        panel.refresh(cx);
        panel
    }

    /// Reads containers and images again.
    pub(super) fn refresh(&mut self, cx: &mut Context<Self>) {
        self.loading = true;
        self.exec(
            command::list_containers(),
            QUICK_TIMEOUT_SECS,
            cx,
            |this, output, cx| {
                this.loading = false;
                match checked(output).and_then(|stdout| parse::containers(&stdout)) {
                    Ok(containers) => this.containers = containers,
                    Err(error) => this.show_error(&error),
                }
                this.clamp_cursor();
                if !this.missing {
                    this.refresh_images(cx);
                }
            },
        );
        cx.notify();
    }

    fn refresh_images(&mut self, cx: &mut Context<Self>) {
        self.exec(
            command::list_images(),
            QUICK_TIMEOUT_SECS,
            cx,
            |this, output, _| {
                match checked(output).and_then(|stdout| parse::images(&stdout)) {
                    Ok(images) => this.images = images,
                    Err(error) => this.show_error(&error),
                }
                this.clamp_cursor();
            },
        );
    }

    pub(super) fn show_error(&mut self, error: &KError) {
        if matches!(error, KError::NotFound(what) if what == "docker") {
            self.missing = true;
            self.notice = None;
        } else {
            self.notice = Some(Notice::error(error));
        }
    }

    pub(super) fn set_tab(&mut self, tab: DockerTab, cx: &mut Context<Self>) {
        self.tab = tab;
        self.cursor = None;
        self.danger = None;
        cx.notify();
    }

    fn clamp_cursor(&mut self) {
        let len = self.row_count();
        self.cursor = self.cursor.filter(|index| *index < len);
    }

    pub(super) fn row_count(&self) -> usize {
        match self.tab {
            DockerTab::Containers => self.containers.len(),
            DockerTab::Images => self.images.len(),
        }
    }

    fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        self.cursor = step_cursor(self.cursor, delta, self.row_count());
        self.danger = None;
        cx.notify();
    }

    fn open_selected(&mut self, cx: &mut Context<Self>) {
        if self.tab == DockerTab::Containers
            && let Some(container) = self.cursor.and_then(|i| self.containers.get(i))
        {
            let name = container.name.clone();
            self.show_logs(name, cx);
        }
    }

    fn delete_selected(&mut self, cx: &mut Context<Self>) {
        match self.tab {
            DockerTab::Containers => {
                if let Some(container) = self.cursor.and_then(|i| self.containers.get(i)) {
                    let name = container.name.clone();
                    self.container_action(name, ContainerAction::Remove, false, cx);
                }
            }
            DockerTab::Images => {
                if let Some(image) = self.cursor.and_then(|i| self.images.get(i)) {
                    let reference = image_reference(image);
                    self.remove_image(reference, false, cx);
                }
            }
        }
    }

    pub(super) fn wire_actions(
        &self,
        root: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        root.key_context(PANEL)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Refresh, _, cx| this.refresh(cx)))
            .on_action(cx.listener(|this, _: &Cancel, _, cx| {
                this.danger = None;
                this.logs = None;
                cx.notify();
            }))
    }

    pub(super) fn wire_list_actions(
        &self,
        list: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        list.key_context(LIST)
            .track_focus(&self.list_focus)
            .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &Open, _, cx| this.open_selected(cx)))
            .on_action(cx.listener(|this, _: &Delete, _, cx| this.delete_selected(cx)))
    }
}
