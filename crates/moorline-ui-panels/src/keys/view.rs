//! The key manager panel.

use super::import::{self, KeyImportError};
use super::key_file::{self, KeyFileError};
use crate::actions::{
    Cancel, Delete, LIST, NewItem, Open, PANEL, Refresh, SelectNext, SelectPrevious,
};
use crate::common::{BusEvent, CoreRuntime, Notice, listen};
use gpui::{
    App, AppContext as _, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable,
    PathPromptOptions, SharedString, Subscription, Task, Window,
};
use gpui_component::input::{InputEvent, InputState};
use moorline_api::core::Core;
use moorline_api::event::CoreEvent;
use moorline_api::ids::IdentityId;
use moorline_api::model::{Host, Identity, IdentityKind};
use moorline_api::secret::Secret;
use moorline_api::{KError, KResult};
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
    pub fn new(core: Core, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let label_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t!("keys.label_placeholder").into_owned())
        });
        let path_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t!("keys.path_placeholder").into_owned())
                .default_value(default_key_path())
        });
        let passphrase_input = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder(t!("keys.passphrase_placeholder").into_owned())
        });
        let submit = |input: &Entity<InputState>, window: &mut Window, cx: &mut Context<Self>| {
            cx.subscribe_in(
                input,
                window,
                |this: &mut Self, _, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        this.submit(window, cx);
                    }
                },
            )
        };
        let subscriptions = vec![
            submit(&label_input, window, cx),
            submit(&path_input, window, cx),
            submit(&passphrase_input, window, cx),
        ];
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

    pub(super) fn open_form(&mut self, form: KeyForm, window: &mut Window, cx: &mut Context<Self>) {
        self.form = form;
        self.generated = None;
        self.notice = None;
        self.label_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.passphrase_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        let first = match form {
            KeyForm::Import => &self.path_input,
            KeyForm::Generate | KeyForm::None => &self.label_input,
        };
        first.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    pub(super) fn close_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.form = KeyForm::None;
        self.confirm_delete = None;
        window.focus(&self.list_focus, cx);
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.form {
            KeyForm::Generate => self.generate(cx),
            KeyForm::Import => self.import(window, cx),
            KeyForm::None => {}
        }
    }

    pub(super) fn generate(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let label = self.label_input.read(cx).value().trim().to_owned();
        let label = if label.is_empty() {
            t!("keys.default_label").into_owned()
        } else {
            label
        };
        let identities = self.core.identities.clone();
        self.busy = true;
        self.runtime.run(
            cx,
            async move { identities.generate_key(label).await },
            |this, result, cx| {
                this.busy = false;
                match result {
                    Ok((id, public_key)) => {
                        this.form = KeyForm::None;
                        this.generated =
                            Some((t!("keys.generated").into_owned().into(), public_key));
                        this.notice = None;
                        cx.emit(KeyManagerEvent::Added(id));
                        this.reload(cx);
                    }
                    Err(error) => this.notice = Some(Notice::error(&error)),
                }
                cx.notify();
            },
        );
    }

    pub(super) fn import(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let path = self.path_input.read(cx).value().trim().to_owned();
        if path.is_empty() {
            self.notice = Some(Notice::error_text(t!("keys.path_missing").into_owned()));
            cx.notify();
            return;
        }
        let label = self.label_input.read(cx).value().to_string();
        let passphrase = self.passphrase_input.read(cx).value();
        let passphrase = (!passphrase.is_empty()).then(|| Secret::new(passphrase.to_string()));
        let store_copy = self.store_copy;
        let identities = self.core.identities.clone();
        let prepared = self.runtime.spawn_blocking(move || {
            import::prepare(&path, &label, store_copy)
                .map_err(|error| KError::Invalid(import_error_text(&error)))
        });
        self.busy = true;
        self.runtime.run(
            cx,
            async move {
                let key = prepared.await?;
                identities
                    .add_identity(key.label, key.kind, key.private_key, passphrase)
                    .await
            },
            |this, result, cx| {
                this.busy = false;
                match result {
                    Ok(id) => {
                        this.form = KeyForm::None;
                        this.notice = Some(Notice::info(t!("keys.imported").into_owned()));
                        cx.emit(KeyManagerEvent::Added(id));
                        this.reload(cx);
                    }
                    Err(KError::Invalid(text)) => this.notice = Some(Notice::error_text(text)),
                    Err(error) => this.notice = Some(Notice::error(&error)),
                }
                cx.notify();
            },
        );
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
            // The panel may have closed while the dialog was open.
            let _closed = this.update_in(cx, |this, window, cx| {
                this.path_input
                    .update(cx, |input, cx| input.set_value(path, window, cx));
            });
        })
        .detach();
    }

    /// Copies the public key of `identity` (reading a key file's `.pub` when needed).
    pub(super) fn copy_public_key(&mut self, identity: &Identity, cx: &mut Context<Self>) {
        let public_key = match &identity.kind {
            IdentityKind::StoredKey { public_key, .. }
            | IdentityKind::Certificate { public_key, .. } => Some(public_key.clone()),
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
                None
            }
            IdentityKind::Password | IdentityKind::Agent { .. } => None,
        };
        if let Some(line) = public_key {
            self.write_clipboard(line, cx);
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
                match result {
                    Ok(()) => this.notice = Some(Notice::info(t!("keys.deleted").into_owned())),
                    Err(error) => this.notice = Some(Notice::error(&error)),
                }
                this.reload(cx);
                cx.notify();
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

    pub(super) fn selected(&self) -> Option<&Identity> {
        self.cursor.and_then(|index| self.identities.get(index))
    }

    fn on_new(&mut self, _: &NewItem, window: &mut Window, cx: &mut Context<Self>) {
        self.open_form(KeyForm::Generate, window, cx);
    }

    fn on_cancel(&mut self, _: &Cancel, window: &mut Window, cx: &mut Context<Self>) {
        self.close_form(window, cx);
    }

    fn on_refresh(&mut self, _: &Refresh, _: &mut Window, cx: &mut Context<Self>) {
        self.reload(cx);
    }

    fn on_step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let len = self.identities.len();
        if len == 0 {
            return;
        }
        self.cursor = Some(match self.cursor {
            None => 0,
            Some(current) => current.saturating_add_signed(delta).min(len - 1),
        });
        self.confirm_delete = None;
        cx.notify();
    }

    fn on_open(&mut self, _: &Open, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(identity) = self.selected().cloned() {
            self.copy_public_key(&identity, cx);
        }
    }

    fn on_delete(&mut self, _: &Delete, _: &mut Window, cx: &mut Context<Self>) {
        self.confirm_delete = self.selected().map(|identity| identity.id);
        cx.notify();
    }

    /// Wires the panel's keyboard actions onto its root element.
    pub(super) fn actions(
        &self,
        root: gpui::Stateful<gpui::Div>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        use gpui::InteractiveElement as _;
        root.key_context(PANEL)
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::on_new))
            .on_action(cx.listener(Self::on_cancel))
            .on_action(cx.listener(Self::on_refresh))
    }

    pub(super) fn list_actions(
        &self,
        list: gpui::Stateful<gpui::Div>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        use gpui::InteractiveElement as _;
        list.key_context(LIST)
            .track_focus(&self.list_focus)
            .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| this.on_step(-1, cx)))
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.on_step(1, cx)))
            .on_action(cx.listener(Self::on_open))
            .on_action(cx.listener(Self::on_delete))
    }
}

fn proxy_identity(host: &Host) -> Option<IdentityId> {
    use moorline_api::model::ProxySpec;
    match &host.proxy {
        Some(ProxySpec::Socks5(server) | ProxySpec::Http(server)) => server.identity,
        Some(ProxySpec::Command { .. }) | None => None,
    }
}

/// `~/.ssh/id_ed25519` when it exists, else empty.
fn default_key_path() -> String {
    dirs::home_dir()
        .map(|home| home.join(".ssh").join("id_ed25519"))
        .filter(|path| path.exists())
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn import_error_text(error: &KeyImportError) -> String {
    match error {
        KeyImportError::Read(detail) => t!("keys.read_failed", detail = detail).into_owned(),
        KeyImportError::Key(KeyFileError::NotAKey) => t!("keys.not_a_key").into_owned(),
        KeyImportError::Key(KeyFileError::Damaged) => t!("keys.damaged").into_owned(),
        KeyImportError::NoPublicKey => t!("keys.no_public_key").into_owned(),
    }
}

/// Short text for the kind of an identity: `ssh-ed25519`, `password`, `key file …`.
pub(super) fn kind_text(kind: &IdentityKind) -> String {
    let key_type = |line: &str| {
        line.split_whitespace()
            .next()
            .unwrap_or_default()
            .to_owned()
    };
    match kind {
        IdentityKind::StoredKey {
            public_key,
            has_passphrase,
        } => {
            let mut text = key_type(public_key);
            if *has_passphrase {
                text = t!("keys.with_passphrase", kind = text).into_owned();
            }
            text
        }
        IdentityKind::KeyFile { path, .. } => t!("keys.kind_file", path = path).into_owned(),
        IdentityKind::Password => t!("keys.kind_password").into_owned(),
        IdentityKind::Agent { .. } => t!("keys.kind_agent").into_owned(),
        IdentityKind::Certificate { certificate, .. } => key_type(certificate),
    }
}

/// The fingerprint shown under a key: of its public key, or the agent key it pins.
pub(super) fn fingerprint_text(kind: &IdentityKind) -> Option<String> {
    match kind {
        IdentityKind::StoredKey { public_key, .. }
        | IdentityKind::Certificate { public_key, .. } => key_file::fingerprint(public_key),
        IdentityKind::Agent { fingerprint } => fingerprint.clone(),
        IdentityKind::KeyFile { .. } | IdentityKind::Password => None,
    }
}
