//! The key manager panel: its state, loading, copying, deleting and keys.

use super::import;
use super::texts::{default_key_path, proxy_identity};
use crate::actions::{
    Cancel, Delete, LIST, NewItem, Open, PANEL, Refresh, SelectNext, SelectPrevious,
};
use crate::common::{BusEvent, CoreRuntime, Notice, listen, on_enter, step_cursor};
use gpui::{
    App, AppContext as _, ClipboardItem, Context, Div, Entity, EventEmitter, FocusHandle,
    Focusable, InteractiveElement as _, SharedString, Stateful, Subscription, Task, Window,
};
use gpui_component::input::InputState;
use moorline_api::KResult;
use moorline_api::core::Core;
use moorline_api::event::CoreEvent;
use moorline_api::ids::IdentityId;
use moorline_api::model::{Host, Identity, IdentityKind};
use rust_i18n::t;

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
}

/// Keys and passwords in the vault: generate an ed25519 key, import a key file, copy a public
/// key, delete. Secrets never come back out: only public keys are shown or copied.
pub struct KeyManager {
    pub(super) core: Core,
    pub(super) runtime: CoreRuntime,
    pub(super) focus: FocusHandle,
    pub(super) list_focus: FocusHandle,
    pub(super) identities: Vec<Identity>,
    pub(super) hosts: Vec<Host>,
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
    /// Every identity in the vault, with the forms to add more.
    pub fn new(core: Core, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder = |key: &str| t!(key).into_owned();
        let label_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(placeholder("keys.label_placeholder"))
        });
        let path_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder("keys.path_placeholder"))
                .default_value(default_key_path())
        });
        let passphrase_input = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder(placeholder("keys.passphrase_placeholder"))
        });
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
        manager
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

    /// Copies the public key of `identity` (reading a key file's `.pub` when needed).
    pub(super) fn copy_public_key(&mut self, identity: &Identity, cx: &mut Context<Self>) {
        match &identity.kind {
            IdentityKind::StoredKey { public_key, .. }
            | IdentityKind::Certificate { public_key, .. } => {
                self.write_clipboard(public_key.clone(), cx)
            }
            IdentityKind::KeyFile { path, .. } => {
                let path = path.clone();
                let read = self
                    .runtime
                    .spawn_blocking(move || import::public_key_of_file(&path));
                self.runtime.run(cx, read, |this, result, cx| {
                    match result {
                        Ok(line) => this.write_clipboard(line, cx),
                        Err(error) => this.notice = Some(Notice::error(&error)),
                    }
                    cx.notify();
                });
            }
            IdentityKind::Password | IdentityKind::Agent { .. } => {}
        }
        cx.notify();
    }

    pub(super) fn write_clipboard(&mut self, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.notice = Some(Notice::info(t!("keys.copied").into_owned()));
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

    /// Labels of the hosts that log in with `identity` or use it as a proxy password.
    pub(super) fn used_by(&self, identity: IdentityId) -> Vec<&str> {
        self.hosts
            .iter()
            .filter(|host| {
                host.identity == Some(identity) || proxy_identity(host) == Some(identity)
            })
            .map(|host| host.label.as_str())
            .collect()
    }

    fn selected(&self) -> Option<&Identity> {
        self.cursor.and_then(|index| self.identities.get(index))
    }

    /// Wires the panel-wide keys onto its root element.
    pub(super) fn actions(&self, root: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        root.key_context(PANEL)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &NewItem, window, cx| {
                this.open_form(KeyForm::Generate, window, cx)
            }))
            .on_action(cx.listener(|this, _: &Cancel, window, cx| this.close_form(window, cx)))
            .on_action(cx.listener(|this, _: &Refresh, _, cx| this.reload(cx)))
    }

    /// The list keys: arrows move, Enter copies the public key, Delete asks to delete.
    pub(super) fn list_actions(
        &self,
        list: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        list.key_context(LIST)
            .track_focus(&self.list_focus)
            .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &Open, _, cx| {
                if let Some(identity) = this.selected().cloned() {
                    this.copy_public_key(&identity, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Delete, _, cx| {
                this.confirm_delete = this.selected().map(|identity| identity.id);
                cx.notify();
            }))
    }

    fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        self.cursor = step_cursor(self.cursor, delta, self.identities.len());
        self.confirm_delete = None;
        cx.notify();
    }
}
