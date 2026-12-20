use super::check_new_master;
use crate::services::Services;
use gpui::{
    AnyElement, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement, Render, Styled, Subscription, Task,
    Window, div, prelude::FluentBuilder as _, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::checkbox::Checkbox;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::{ActiveTheme as _, v_flex};
use moorline_api::KError;
use moorline_api::secret::Secret;
use moorline_api::store::VaultStatus;
use rust_i18n::t;

/// Width of the unlock form.
const FORM_WIDTH: f32 = 360.;

/// The vault opened.
#[derive(Debug, Clone)]
pub struct Unlocked;

/// The first screen: create the vault (new install) or unlock it with the master password.
/// Tries the OS keyring first when the user chose "remember on this device".
pub struct UnlockView {
    creating: bool,
    password: Entity<InputState>,
    repeat: Entity<InputState>,
    remember: bool,
    busy: bool,
    error: Option<String>,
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
    /// The screen for a vault in `status`: create it, or unlock it (from the keyring first).
    pub fn new(status: VaultStatus, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let creating = status == VaultStatus::Uninitialized;
        let password = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder(t!("unlock.master_password").into_owned())
        });
        let repeat = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder(t!("unlock.repeat_password").into_owned())
        });
        let subscriptions = vec![
            cx.subscribe_in(&password, window, Self::submit_on_enter),
            cx.subscribe_in(&repeat, window, Self::submit_on_enter),
        ];
        let mut view = Self {
            creating,
            password,
            repeat,
            remember: false,
            busy: false,
            error: None,
            _subscriptions: subscriptions,
            _work: None,
        };
        if status == VaultStatus::Locked {
            view.try_keyring(window, cx);
        }
        view
    }

    /// A new install: the vault is created, not unlocked.
    pub fn is_creating(&self) -> bool {
        self.creating
    }

    fn submit_on_enter(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, InputEvent::PressEnter { .. }) {
            self.submit(window, cx);
        }
    }

    /// Why the last attempt failed.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn try_keyring(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let core = Services::core(cx);
        let attempt = Services::call(cx, async move { core.vault.unlock_from_keyring().await });
        self.busy = true;
        self._work = Some(cx.spawn_in(window, async move |this, cx| {
            let opened = attempt.await;
            let _gone = this.update(cx, |this, cx| {
                this.busy = false;
                match opened {
                    Ok(true) => cx.emit(Unlocked),
                    Ok(false) => {}
                    Err(error) => tracing::debug!(%error, "keyring unlock unavailable"),
                }
                cx.notify();
            });
        }));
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
            self.error = Some(message);
            cx.notify();
            return;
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
        match opened {
            Ok(()) => cx.emit(Unlocked),
            Err(KError::AuthFailed(_)) => {
                self.error = Some(t!("unlock.wrong_password").into_owned())
            }
            Err(error) => self.error = Some(error.to_string()),
        }
        if self.error.is_some() {
            self.password
                .update(cx, |input, cx| input.focus(window, cx));
        }
        cx.notify();
    }
}

impl UnlockView {
    /// The fields (`unlock-password`, `unlock-repeat` in tests), "remember" and the button.
    fn render_fields(&self, cx: &mut Context<Self>) -> AnyElement {
        let label = if self.creating {
            t!("unlock.create")
        } else {
            t!("unlock.unlock")
        };
        v_flex()
            .gap_3()
            .child(
                div()
                    .debug_selector(|| "unlock-password".to_owned())
                    .child(Input::new(&self.password)),
            )
            .when(self.creating, |form| {
                form.child(
                    div()
                        .debug_selector(|| "unlock-repeat".to_owned())
                        .child(Input::new(&self.repeat)),
                )
            })
            .child(
                Checkbox::new("unlock-remember")
                    .label(t!("unlock.remember").into_owned())
                    .checked(self.remember)
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.remember = *checked;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("unlock-submit")
                    .debug_selector(|| "unlock-submit".to_owned())
                    .label(label.into_owned())
                    .primary()
                    .loading(self.busy)
                    .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
            )
            .into_any_element()
    }
}

impl Render for UnlockView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = if self.creating {
            t!("unlock.create_title")
        } else {
            t!("unlock.unlock_title")
        };
        let fields = self.render_fields(cx);
        let theme = cx.theme();
        let form = v_flex()
            .w(px(FORM_WIDTH))
            .gap_3()
            .child(div().text_xl().child(t!("app.name").into_owned()))
            .child(
                div()
                    .text_color(theme.muted_foreground)
                    .child(title.into_owned()),
            )
            .when(self.creating, |form| {
                form.child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(t!("unlock.create_hint").into_owned()),
                )
            })
            .child(fields)
            .when_some(self.error.clone(), |form, error| {
                form.child(div().text_sm().text_color(theme.danger).child(error))
            });
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .bg(theme.background)
            .child(form)
    }
}
