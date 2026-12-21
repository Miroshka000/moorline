//! The `~/.ssh/config` import wizard: choose a file, look at what it holds, take what you want.

use super::plan::ImportChoice;
use crate::actions::{Cancel, PANEL, Save};
use crate::common::{CoreRuntime, Notice, on_enter, pick_file_into};
use gpui::{
    AppContext as _, Context, Div, Entity, EventEmitter, FocusHandle, InteractiveElement as _,
    Stateful, Subscription, Window,
};
use gpui_component::input::InputState;
use moorline_api::KResult;
use moorline_api::core::Core;
use moorline_api::model::{Host, Identity};
use moorline_api::store::ImportPreview;
use std::path::PathBuf;

/// What the wizard tells the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportEvent {
    /// The import saved this many hosts and key file identities.
    Imported {
        /// Hosts saved, jump hosts that came along included.
        hosts: usize,
        /// Key files added as `KeyFile` identities.
        keys: usize,
    },
    /// The user is done with the wizard (after importing or without).
    Closed,
}

/// Import from an OpenSSH config: preview first, then save the checked hosts (with the jump
/// hosts they need) and the referenced key files.
pub struct ImportWizard {
    pub(super) core: Core,
    pub(super) runtime: CoreRuntime,
    pub(super) focus: FocusHandle,
    pub(super) path_input: Entity<InputState>,
    pub(super) choice: Option<ImportChoice>,
    pub(super) notice: Option<Notice>,
    pub(super) busy: bool,
    /// Hosts and keys saved by the last import.
    pub(super) done: Option<(usize, usize)>,
    /// What `~` in key paths means.
    pub(super) home: Option<PathBuf>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ImportEvent> for ImportWizard {}

impl ImportWizard {
    /// The wizard, with `~/.ssh/config` filled in as the file to read.
    pub fn new(core: Core, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let home = dirs::home_dir();
        let default_path = home
            .as_ref()
            .map(|home| {
                home.join(".ssh")
                    .join("config")
                    .to_string_lossy()
                    .into_owned()
            })
            .unwrap_or_default();
        let path_input = cx.new(|cx| InputState::new(window, cx).default_value(default_path));
        let subscriptions = vec![on_enter(&path_input, window, cx, |this, _, _, cx| {
            this.preview(cx)
        })];
        Self {
            core,
            runtime: CoreRuntime::current(),
            focus: cx.focus_handle(),
            path_input,
            choice: None,
            notice: None,
            busy: false,
            done: None,
            home,
            _subscriptions: subscriptions,
        }
    }

    /// Parses the file (nothing is saved yet).
    pub(super) fn preview(&mut self, cx: &mut Context<Self>) {
        let path = PathBuf::from(self.path_input.read(cx).value().trim());
        let (importer, store, identities) = (
            self.core.ssh_config.clone(),
            self.core.hosts.clone(),
            self.core.identities.clone(),
        );
        let parsed = self.runtime.spawn_blocking(move || importer.preview(&path));
        self.busy = true;
        self.done = None;
        self.runtime.run(
            cx,
            async move {
                Ok((
                    parsed.await?,
                    store.hosts().await?,
                    identities.identities().await?,
                ))
            },
            |this, result: KResult<(ImportPreview, Vec<Host>, Vec<Identity>)>, cx| {
                this.busy = false;
                match result {
                    Ok((preview, hosts, identities)) => {
                        this.notice = None;
                        let home = this.home.as_deref();
                        this.choice = Some(ImportChoice::new(preview, &hosts, &identities, home));
                    }
                    Err(error) => this.notice = Some(Notice::error(&error)),
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    pub(super) fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        pick_file_into(self.path_input.clone(), window, cx, |this, _, cx| {
            this.preview(cx)
        });
    }

    pub(super) fn close(&mut self, cx: &mut Context<Self>) {
        cx.emit(ImportEvent::Closed);
    }

    pub(super) fn wire_actions(
        &self,
        root: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        root.key_context(PANEL)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Save, _, cx| this.import(cx)))
            .on_action(cx.listener(|this, _: &Cancel, _, cx| this.close(cx)))
    }
}

impl gpui::Focusable for ImportWizard {
    /// The file field: Enter shows what the file holds.
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        gpui::Focusable::focus_handle(self.path_input.read(cx), cx)
    }
}
