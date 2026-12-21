use crate::services::Services;
use crate::unlock::check_new_master;
use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement, Render, Styled, Task, Window,
    div, prelude::FluentBuilder as _, px,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::input::InputState;
use gpui_component::{ActiveTheme as _, h_flex, v_flex};
use moorline_api::KError;
use moorline_api::secret::Secret;
use moorline_ui_panels::look::{field, text_button, text_field};
use rust_i18n::t;

const WIDTH: f32 = 300.;

/// Settings → Vault: changing the master password.
pub struct MasterPasswordView {
    current: Entity<InputState>,
    new: Entity<InputState>,
    repeat: Entity<InputState>,
    /// Whether the last change worked, and what to say about it.
    status: Option<(bool, String)>,
    _work: Option<Task<()>>,
}

impl MasterPasswordView {
    /// Empty fields for the current and the new password.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut masked = || cx.new(|cx| InputState::new(window, cx).masked(true));
        Self {
            current: masked(),
            new: masked(),
            repeat: masked(),
            status: None,
            _work: None,
        }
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

impl Render for MasterPasswordView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let password = |name: String, input: &Entity<InputState>, cx: &Context<Self>| {
            field(name, text_field(input), None, cx)
        };
        let change = text_button("vault-change", t!("vault.change").into_owned())
            .primary()
            .on_click(cx.listener(|this, _, window, cx| this.change_master(window, cx)));
        let danger = cx.theme().danger;
        let status = self.status.clone().map(|(ok, text)| {
            div()
                .text_sm()
                .when(!ok, |line| line.text_color(danger))
                .child(text)
        });
        v_flex()
            .w(px(WIDTH))
            .gap_3()
            .child(password(
                t!("vault.current").into_owned(),
                &self.current,
                cx,
            ))
            .child(password(t!("vault.new").into_owned(), &self.new, cx))
            .child(password(t!("vault.repeat").into_owned(), &self.repeat, cx))
            .child(h_flex().gap_3().child(change).children(status))
    }
}
