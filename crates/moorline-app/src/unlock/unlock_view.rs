use super::check_new_master;
use crate::brand::Harbor;
use crate::services::Services;
use gpui::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, Subscription, Task,
    Window,
};
use gpui_component::input::{InputEvent, InputState};
use moorline_api::KError;
use moorline_api::secret::Secret;
use moorline_api::store::VaultStatus;
use rust_i18n::t;

/// How hard a keystroke and a refused password push the boat, in radians per second.
const KEYSTROKE: f32 = 0.09;
const REFUSAL: f32 = -1.1;

/// The vault opened.
#[derive(Debug, Clone)]
pub struct Unlocked;

/// The first screen: create the vault (new install) or unlock it with the master password. The
/// boat of the icon lies moored to the form; typing rocks it, a wrong password jerks its line.
///
/// It never reads the OS keyring: opening the core already did, and after "Lock the vault" the
/// remembered key must not open the vault again behind the user's back.
pub struct UnlockView {
    pub(super) creating: bool,
    pub(super) password: Entity<InputState>,
    pub(super) repeat: Entity<InputState>,
    pub(super) remember: bool,
    pub(super) busy: bool,
    pub(super) error: Option<String>,
    pub(super) harbor: Harbor,
    _subscriptions: Vec<Subscription>,
    _work: Option<Task<()>>,
}

impl EventEmitter<Unlocked> for UnlockView {}

impl Focusable for UnlockView {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        self.password.read(cx).focus_handle(cx)
    }
}

impl UnlockView {
    /// The screen for a vault in `status`: create it, or unlock it.
    pub fn new(status: VaultStatus, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = |cx: &mut Context<Self>, window: &mut Window| {
            cx.new(|cx| InputState::new(window, cx).masked(true))
        };
        let (password, repeat) = (field(cx, window), field(cx, window));
        let subscriptions = vec![
            cx.subscribe_in(&password, window, Self::on_input),
            cx.subscribe_in(&repeat, window, Self::on_input),
        ];
        Self {
            creating: status == VaultStatus::Uninitialized,
            password,
            repeat,
            remember: false,
            busy: false,
            error: None,
            harbor: Harbor::default(),
            _subscriptions: subscriptions,
            _work: None,
        }
    }

    /// How the boat lies at the quay now.
    pub fn harbor(&self) -> Harbor {
        self.harbor
    }

    /// The boat has come home: from now on this screen draws it, as `harbor` leaves it.
    pub fn moor(&mut self, harbor: Harbor, cx: &mut Context<Self>) {
        self.harbor = harbor;
        cx.notify();
    }

    /// A new install: the vault is created, not unlocked.
    pub fn is_creating(&self) -> bool {
        self.creating
    }

    fn on_input(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::PressEnter { .. } => self.submit(window, cx),
            InputEvent::Change => {
                self.harbor.nudge(KEYSTROKE);
                cx.notify();
            }
            _ => {}
        }
    }

    /// Why the last attempt failed.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Creates or unlocks the vault with what was typed; the fields are emptied right away.
    pub fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let password = self.password.read(cx).value().to_string();
        let repeated = self.repeat.read(cx).value().to_string();
        let checked = if self.creating {
            check_new_master(&password, &repeated).map_err(|problem| problem.message())
        } else if password.is_empty() {
            Err(t!("unlock.empty").into_owned())
        } else {
            Ok(())
        };
        if let Err(message) = checked {
            return self.refuse(message, cx);
        }
        for input in [&self.password, &self.repeat] {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        let master = Secret::new(password);
        let core = Services::core(cx);
        let (creating, remember) = (self.creating, self.remember);
        let open = Services::call(cx, async move {
            if creating {
                core.vault.initialize(master, remember).await
            } else {
                core.vault.unlock(master, remember).await
            }
        });
        self.busy = true;
        self.error = None;
        self._work = Some(cx.spawn_in(window, async move |this, cx| {
            let opened = open.await;
            let _gone = this.update_in(cx, |this, window, cx| this.finish(opened, window, cx));
        }));
        cx.notify();
    }

    fn finish(
        &mut self,
        opened: moorline_api::KResult<()>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.busy = false;
        let refused = match opened {
            Ok(()) => return cx.emit(Unlocked),
            Err(KError::AuthFailed(_)) => t!("unlock.wrong_password").into_owned(),
            Err(error) => error.to_string(),
        };
        self.password
            .update(cx, |input, cx| input.focus(window, cx));
        self.refuse(refused, cx);
    }

    /// Says why the vault stays closed; the boat pulls at its line.
    fn refuse(&mut self, why: String, cx: &mut Context<Self>) {
        self.error = Some(why);
        self.harbor.nudge(REFUSAL);
        cx.notify();
    }
}
