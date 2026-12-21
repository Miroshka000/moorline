//! The key manager panel: its state, loading, copying, deleting and keys.

use super::SavedPasswords;
use super::found::{FoundKey, keys_in};
use super::reveal::ShownPassword;
use super::texts::{default_key_path, host_uses_identity};
use crate::common::{BusEvent, CoreRuntime, Notice, listen, on_enter};
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, SharedString,
    Subscription, Task, Window,
};
use gpui_component::input::InputState;
use moorline_api::KResult;
use moorline_api::core::Core;
use moorline_api::event::CoreEvent;
use moorline_api::ids::IdentityId;
use moorline_api::model::{Host, Identity};
use rust_i18n::t;
use std::path::PathBuf;

/// Which form is open above the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum KeyForm {
    None,
    Generate,
    Import,
}

/// What the key manager tells the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyManagerEvent {
    /// An identity was added (generated or imported).
    Added(IdentityId),
    /// The user looked at the saved password of the identity called `label`.
    PasswordShown { label: String },
    /// The user copied it.
    PasswordCopied { label: String },
}

/// Keys and passwords in the vault: generate an ed25519 key, import a key file, copy a public
/// key, delete. Private keys never come back out; a saved password is shown or copied when the
/// user asks for it, one at a time and for a while.
pub struct KeyManager {
    pub(super) core: Core,
    pub(super) runtime: CoreRuntime,
    pub(super) focus: FocusHandle,
    pub(super) list_focus: FocusHandle,
    pub(super) identities: Vec<Identity>,
    pub(super) hosts: Vec<Host>,
    /// The user's `.ssh` folder; `None` looks nowhere.
    keys_dir: Option<PathBuf>,
    /// The way to the saved passwords; without it none can be shown.
    pub(super) passwords: Option<SavedPasswords>,
    /// The password on the screen.
    pub(super) shown: Option<ShownPassword>,
    /// The private keys lying in it, those the vault has included.
    pub(super) found: Vec<FoundKey>,
    pub(super) cursor: Option<usize>,
    pub(super) form: KeyForm,
    pub(super) notice: Option<Notice>,
    pub(super) confirm_delete: Option<IdentityId>,
    /// The public key of the key just generated, shown until the next action.
    pub(super) generated: Option<(SharedString, String)>,
    pub(super) store_copy: bool,
    pub(super) busy: bool,
    pub(super) label_input: Entity<InputState>,
    pub(super) path_input: Entity<InputState>,
    pub(super) passphrase_input: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
    _bus: Task<()>,
}

impl EventEmitter<KeyManagerEvent> for KeyManager {}

impl Focusable for KeyManager {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl KeyManager {
    /// Every identity in the vault, with the forms to add more and the keys of `keys_dir` (the
    /// user's `.ssh` folder) that the vault does not have. `passwords` lets the user look at the
    /// saved ones.
    pub fn new(
        core: Core,
        keys_dir: Option<PathBuf>,
        passwords: Option<SavedPasswords>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let [label_input, path_input, passphrase_input] = form_inputs(window, cx);
        let subscriptions = [&label_input, &path_input, &passphrase_input]
            .into_iter()
            .map(|input| {
                on_enter(input, window, cx, |this: &mut Self, _, window, cx| {
                    this.submit(window, cx)
                })
            })
            .collect();
        let bus = listen(
            &core,
            window,
            cx,
            |this: &mut Self, event, _, cx| match event {
                BusEvent::Core(CoreEvent::HostsChanged | CoreEvent::VaultUnlocked)
                | BusEvent::Resync => this.reload(cx),
                BusEvent::Core(CoreEvent::VaultLocked) => this.hide_password(cx),
                // The lines of the hosts that use a key.
                BusEvent::Core(CoreEvent::SessionState { .. }) => cx.notify(),
                BusEvent::Core(_) => {}
            },
        );
        let mut manager = Self {
            core,
            runtime: CoreRuntime::current(),
            focus: cx.focus_handle(),
            list_focus: cx.focus_handle(),
            identities: Vec::new(),
            hosts: Vec::new(),
            keys_dir,
            passwords,
            shown: None,
            found: Vec::new(),
            cursor: None,
            form: KeyForm::None,
            notice: None,
            confirm_delete: None,
            generated: None,
            store_copy: true,
            busy: false,
            label_input,
            path_input,
            passphrase_input,
            _subscriptions: subscriptions,
            _bus: bus,
        };
        manager.reload(cx);
        manager.look_for_keys(cx);
        manager
    }

    /// Looks into the `.ssh` folder. Nothing is kept of what is secret there.
    pub(super) fn look_for_keys(&mut self, cx: &mut Context<Self>) {
        let Some(dir) = self.keys_dir.clone() else {
            return;
        };
        let looked = self.runtime.spawn_blocking(move || Ok(keys_in(&dir)));
        self.runtime.run(cx, looked, |this, found, cx| {
            this.found = found.unwrap_or_default();
            cx.notify();
        });
    }

    /// Reads identities and hosts again.
    pub(super) fn reload(&mut self, cx: &mut Context<Self>) {
        let core = self.core.clone();
        self.runtime.run(
            cx,
            async move {
                Ok((
                    core.identities.identities().await?,
                    core.hosts.hosts().await?,
                ))
            },
            |this, result: KResult<(Vec<Identity>, Vec<Host>)>, cx| {
                match result {
                    Ok((identities, hosts)) => {
                        this.identities = identities;
                        this.hosts = hosts;
                        this.cursor = this.cursor.filter(|i| *i < this.identities.len());
                    }
                    Err(error) => this.notice = Some(Notice::error(&error)),
                }
                cx.notify();
            },
        );
    }

    pub(super) fn delete(&mut self, id: IdentityId, cx: &mut Context<Self>) {
        let identities = self.core.identities.clone();
        self.confirm_delete = None;
        self.runtime.run(
            cx,
            async move { identities.delete_identity(id).await },
            |this, result, cx| {
                this.notice = Some(match result {
                    Ok(()) => Notice::info(t!("keys.deleted").into_owned()),
                    Err(error) => Notice::error(&error),
                });
                this.reload(cx);
            },
        );
    }

    /// The hosts that log in with `identity` or use it as a proxy password.
    pub(super) fn used_by(&self, identity: IdentityId) -> Vec<&Host> {
        self.hosts
            .iter()
            .filter(|host| host_uses_identity(host, identity))
            .collect()
    }
}

/// The forms' fields: label, key file (`~/.ssh/id_ed25519` to start with) and passphrase.
fn form_inputs(window: &mut Window, cx: &mut Context<KeyManager>) -> [Entity<InputState>; 3] {
    let placeholder = |key: &str| t!(key).into_owned();
    [
        cx.new(|cx| InputState::new(window, cx).placeholder(placeholder("keys.label_placeholder"))),
        cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder("keys.path_placeholder"))
                .default_value(default_key_path())
        }),
        cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder(placeholder("keys.passphrase_placeholder"))
        }),
    ]
}
