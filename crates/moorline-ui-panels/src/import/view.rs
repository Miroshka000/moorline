//! The `~/.ssh/config` import wizard: choose a file, look at what it holds, take what you want.

use super::plan::{ImportChoice, expand_home};
use crate::actions::{Cancel, PANEL, Save};
use crate::common::{CoreRuntime, Notice};
use crate::keys::key_file;
use gpui::{
    AppContext as _, Context, Div, Entity, EventEmitter, FocusHandle, InteractiveElement as _,
    PathPromptOptions, Stateful, Subscription, Window,
};
use gpui_component::input::{InputEvent, InputState};
use moorline_api::KResult;
use moorline_api::core::Core;
use moorline_api::model::{Host, Identity, IdentityKind};
use moorline_api::store::ImportPreview;
use rust_i18n::t;
use std::path::PathBuf;

/// What the wizard tells the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportEvent {
    Imported {
        hosts: usize,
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
        let subscriptions =
            vec![
                cx.subscribe_in(&path_input, window, |this, _, event: &InputEvent, _, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        this.preview(cx);
                    }
                }),
            ];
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
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = answer.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let path = path.to_string_lossy().into_owned();
            // The wizard may have closed while the dialog was open.
            let _closed = this.update_in(cx, |this, window, cx| {
                this.path_input
                    .update(cx, |input, cx| input.set_value(path, window, cx));
                this.preview(cx);
            });
        })
        .detach();
    }

    /// Saves the checked hosts (and the jump hosts they need) and key files.
    pub(super) fn import(&mut self, cx: &mut Context<Self>) {
        let Some(choice) = self.choice.as_ref() else {
            return;
        };
        let (hosts, added) = choice.hosts_to_save();
        let key_files: Vec<String> = choice
            .key_files_to_add()
            .iter()
            .map(|path| expand_home(path, self.home.as_deref()))
            .collect();
        let (store, identities) = (self.core.hosts.clone(), self.core.identities.clone());
        let kinds = self
            .runtime
            .spawn_blocking(move || Ok(key_file_kinds(key_files)));
        self.busy = true;
        self.runtime.run(
            cx,
            async move {
                let host_count = hosts.len();
                for host in hosts {
                    store.upsert_host(host).await?;
                }
                let keys = kinds.await?;
                let key_count = keys.len();
                for (label, kind) in keys {
                    identities.add_identity(label, kind, None, None).await?;
                }
                Ok((host_count, key_count))
            },
            move |this, result, cx| {
                this.busy = false;
                match result {
                    Ok((hosts, keys)) => {
                        this.choice = None;
                        this.done = Some((hosts, keys));
                        this.notice = (!added.is_empty()).then(|| {
                            Notice::info(
                                t!("import.jumps_added", hosts = added.join(", ")).into_owned(),
                            )
                        });
                        cx.emit(ImportEvent::Imported { hosts, keys });
                    }
                    Err(error) => this.notice = Some(Notice::error(&error)),
                }
                cx.notify();
            },
        );
        cx.notify();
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

/// A `KeyFile` identity for each path, named after the file; whether a passphrase protects it
/// is read from the file when it can be (a missing file is added as unprotected). Blocking.
fn key_file_kinds(paths: Vec<String>) -> Vec<(String, IdentityKind)> {
    paths
        .into_iter()
        .map(|path| {
            let has_passphrase = std::fs::read_to_string(&path)
                .ok()
                .and_then(|text| key_file::inspect(&text).ok())
                .is_some_and(|info| info.encrypted);
            let label = crate::keys::default_label(&path);
            (
                label,
                IdentityKind::KeyFile {
                    path,
                    has_passphrase,
                },
            )
        })
        .collect()
}
