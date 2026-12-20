//! The docker panel: containers, images and logs of one host, over SSH `exec`.

use super::command::{self, LOG_LINES};
use super::parse::{self, image_reference};
use crate::actions::{Cancel, Delete, LIST, Open, PANEL, Refresh, SelectNext, SelectPrevious};
use crate::common::{CoreRuntime, Notice};
use gpui::{
    AppContext as _, Context, Div, Entity, FocusHandle, InteractiveElement as _, Stateful, Window,
};
use gpui_component::input::InputState;
use moorline_api::agent::{Container, ContainerAction, DockerImage};
use moorline_api::core::Core;
use moorline_api::ids::HostId;
use moorline_api::shell::{DockerName, ImageRef};
use moorline_api::ssh::{ConnectOptions, ExecOutput, ExecRequest, SessionLease};
use moorline_api::{KError, KResult};
use rust_i18n::t;
use std::collections::BTreeMap;
use std::time::Duration;

/// Captured output per command (logs of chatty containers stay bounded).
const MAX_OUTPUT_BYTES: usize = 1024 * 1024;
/// Listing and actions; pulling an image may take much longer.
const QUICK_TIMEOUT_SECS: u64 = 30;
const PULL_TIMEOUT_SECS: u64 = 600;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
/// `sh: docker: not found` and friends.
const NOT_FOUND_EXIT: i32 = 127;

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

    /// Runs `command` on the host (connecting first, reconnecting once if the session dropped)
    /// and hands the output to `done`. A command that could not be built goes straight to `done`.
    fn exec(
        &mut self,
        command: KResult<String>,
        timeout_secs: u64,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, KResult<ExecOutput>, &mut Context<Self>) + 'static,
    ) {
        let command = match command {
            Ok(command) => command,
            Err(error) => return done(self, Err(error), cx),
        };
        let (sessions, host, lease) = (self.core.sessions.clone(), self.host, self.session.clone());
        let request = ExecRequest {
            command,
            cwd: None,
            env: BTreeMap::new(),
            stdin: None,
            timeout_secs: Some(timeout_secs),
            pty: false,
            max_output_bytes: Some(MAX_OUTPUT_BYTES),
        };
        let work = async move {
            let options = ConnectOptions {
                reuse: true,
                timeout: Some(CONNECT_TIMEOUT),
                initiator: None,
            };
            let lease = match lease {
                Some(lease) => lease,
                None => sessions.connect(host, options.clone()).await?,
            };
            match sessions.exec(lease.id, request.clone()).await {
                Err(KError::Disconnected | KError::NotFound(_)) => {
                    let lease = sessions.connect(host, options).await?;
                    let output = sessions.exec(lease.id, request).await?;
                    Ok((lease, output))
                }
                output => Ok((lease, output?)),
            }
        };
        self.runtime.run(
            cx,
            work,
            move |this, result: KResult<(SessionLease, ExecOutput)>, cx| {
                let output = result.map(|(lease, output)| {
                    this.session = Some(lease);
                    output
                });
                done(this, output, cx);
                cx.notify();
            },
        );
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

    fn show_error(&mut self, error: &KError) {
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

    /// Runs a container action; Stop and Remove ask first.
    pub(super) fn container_action(
        &mut self,
        name: String,
        action: ContainerAction,
        confirmed: bool,
        cx: &mut Context<Self>,
    ) {
        let dangerous = matches!(action, ContainerAction::Stop | ContainerAction::Remove);
        if dangerous && !confirmed {
            self.danger = Some(Danger::Container { name, action });
            cx.notify();
            return;
        }
        self.danger = None;
        let built =
            DockerName::new(name).and_then(|name| command::container_action(&action, &name));
        self.exec(
            built,
            QUICK_TIMEOUT_SECS,
            cx,
            |this, output, cx| match checked(output) {
                Ok(_) => this.refresh(cx),
                Err(error) => this.show_error(&error),
            },
        );
    }

    pub(super) fn remove_image(&mut self, image: String, confirmed: bool, cx: &mut Context<Self>) {
        if !confirmed {
            self.danger = Some(Danger::RemoveImage(image));
            cx.notify();
            return;
        }
        self.danger = None;
        let built = ImageRef::new(image).and_then(|image| command::remove_image(&image));
        self.exec(
            built,
            QUICK_TIMEOUT_SECS,
            cx,
            |this, output, cx| match checked(output) {
                Ok(_) => this.refresh(cx),
                Err(error) => this.show_error(&error),
            },
        );
    }

    pub(super) fn pull(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let image = self.pull_input.read(cx).value().trim().to_owned();
        if image.is_empty() {
            return;
        }
        self.notice = Some(Notice::info(
            t!("docker.pulling", image = image).into_owned(),
        ));
        self.pull_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        let built = ImageRef::new(image).and_then(|image| command::pull_image(&image));
        self.exec(
            built,
            PULL_TIMEOUT_SECS,
            cx,
            |this, output, cx| match checked(output) {
                Ok(_) => {
                    this.notice = Some(Notice::info(t!("docker.pulled").into_owned()));
                    this.refresh(cx);
                }
                Err(error) => this.show_error(&error),
            },
        );
    }

    pub(super) fn show_logs(&mut self, name: String, cx: &mut Context<Self>) {
        self.logs = Some(Logs {
            container: name.clone(),
            text: String::new(),
            loading: true,
        });
        let built = DockerName::new(name.clone())
            .and_then(|container| command::logs(&container, LOG_LINES));
        self.exec(built, QUICK_TIMEOUT_SECS, cx, move |this, output, _| {
            let text = checked(output).unwrap_or_else(|error| crate::common::format::error(&error));
            if let Some(logs) = this.logs.as_mut().filter(|logs| logs.container == name) {
                logs.text = text;
                logs.loading = false;
            }
        });
        cx.notify();
    }

    /// The image reference of a row, as `docker rmi` takes it.
    pub(super) fn image_ref(image: &DockerImage) -> String {
        image_reference(image)
    }

    fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let len = self.row_count();
        if len > 0 {
            self.cursor = Some(match self.cursor {
                None => 0,
                Some(current) => current.saturating_add_signed(delta).min(len - 1),
            });
            self.danger = None;
            cx.notify();
        }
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

/// The stdout of a command that succeeded; a missing `docker` is `NotFound("docker")`, other
/// failures carry docker's own message.
pub(super) fn checked(output: KResult<ExecOutput>) -> KResult<String> {
    let output = output?;
    match output.exit_code {
        Some(0) => Ok(output.stdout),
        Some(NOT_FOUND_EXIT) => Err(KError::NotFound("docker".into())),
        code => {
            let message = output.stderr.trim();
            let message = if message.is_empty() {
                output.stdout.trim()
            } else {
                message
            };
            Err(KError::Remote(match code {
                Some(code) => format!("{message} (exit {code})"),
                None => message.to_owned(),
            }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(code: i32, stdout: &str, stderr: &str) -> KResult<ExecOutput> {
        Ok(ExecOutput {
            exit_code: Some(code),
            signal: None,
            stdout: stdout.into(),
            stderr: stderr.into(),
            truncated: false,
            duration_ms: 1,
        })
    }

    #[test]
    fn exit_codes_decide_what_the_panel_shows() {
        assert_eq!(checked(output(0, "[]", "")).unwrap(), "[]");
        assert!(matches!(
            checked(output(127, "", "sh: 1: docker: not found")),
            Err(KError::NotFound(what)) if what == "docker"
        ));
        let denied = checked(output(1, "", "permission denied while trying to connect\n"));
        assert!(
            matches!(denied, Err(KError::Remote(message)) if message == "permission denied while trying to connect (exit 1)")
        );
    }
}
