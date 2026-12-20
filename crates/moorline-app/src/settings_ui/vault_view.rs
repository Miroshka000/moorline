use crate::services::Services;
use crate::unlock::check_new_master;
use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement, Render, Styled, Task, Window,
    div, prelude::FluentBuilder as _,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputState};
use gpui_component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use moorline_api::KError;
use moorline_api::secret::Secret;
use rust_i18n::t;

/// Settings → Vault: lock now, change the master password.
pub struct VaultView {
    current: Entity<InputState>,
    new: Entity<InputState>,
    repeat: Entity<InputState>,
    status: Option<(bool, String)>,
    _work: Option<Task<()>>,
}

impl VaultView {
    /// Lock and change-password controls.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let masked = |placeholder: String, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(true)
                    .placeholder(placeholder)
            })
        };
        Self {
            current: masked(t!("vault.current").into_owned(), window, cx),
            new: masked(t!("vault.new").into_owned(), window, cx),
            repeat: masked(t!("vault.repeat").into_owned(), window, cx),
            status: None,
            _work: None,
        }
    }

    fn lock(&mut self, cx: &mut Context<Self>) {
        let core = Services::core(cx);
        let locked = Services::call(cx, async move { core.vault.lock().await });
        self._work = Some(cx.spawn(async move |this, cx| {
            if let Err(error) = locked.await {
                let _gone = this.update(cx, |this, cx| {
                    this.status = Some((false, error.to_string()));
                    cx.notify();
                });
            }
        }));
    }

    fn change_master(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.current.read(cx).value().to_string();
        let new = self.new.read(cx).value().to_string();
        let repeated = self.repeat.read(cx).value().to_string();
        if let Err(problem) = check_new_master(&new, &repeated) {
            self.status = Some((false, problem.message()));
            cx.notify();
            return;
        }
        for input in [&self.current, &self.new, &self.repeat] {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        let (old, new) = (Secret::new(current), Secret::new(new));
        let core = Services::core(cx);
        let changed = Services::call(cx, async move { core.vault.change_master(old, new).await });
        self._work = Some(cx.spawn(async move |this, cx| {
            let result = changed.await;
            let _gone = this.update(cx, |this, cx| {
                this.status = Some(match result {
                    Ok(()) => (true, t!("vault.changed").into_owned()),
                    Err(KError::AuthFailed(_)) => (false, t!("unlock.wrong_password").into_owned()),
                    Err(error) => (false, error.to_string()),
                });
                cx.notify();
            });
        }));
    }
}

impl Render for VaultView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (danger, muted) = (theme.danger, theme.muted_foreground);
        v_flex()
            .w_full()
            .gap_3()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("vault-lock")
                            .label(t!("vault.lock").into_owned())
                            .small()
                            .on_click(cx.listener(|this, _, _, cx| this.lock(cx))),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(t!("vault.lock_hint").into_owned()),
                    ),
            )
            .child(
                v_flex()
                    .gap_2()
                    .max_w(gpui::px(360.))
                    .child(div().text_sm().child(t!("vault.change_title").into_owned()))
                    .child(Input::new(&self.current).small())
                    .child(Input::new(&self.new).small())
                    .child(Input::new(&self.repeat).small())
                    .child(
                        Button::new("vault-change")
                            .label(t!("vault.change").into_owned())
                            .primary()
                            .small()
                            .on_click(
                                cx.listener(|this, _, window, cx| this.change_master(window, cx)),
                            ),
                    ),
            )
            .when_some(self.status.clone(), |column, (ok, text)| {
                column.child(
                    div()
                        .text_sm()
                        .when(!ok, |line| line.text_color(danger))
                        .child(text),
                )
            })
    }
}
