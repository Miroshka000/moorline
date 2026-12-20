//! The "new forward" form: its inputs, opening, closing and submitting it.

use super::form::{DEFAULT_BIND_ADDR, ForwardField, ForwardForm, ForwardType};
use super::view::ForwardsPanel;
use crate::common::{Choice, Notice, host_title, sorted_hosts};
use gpui::{AppContext as _, Context, Entity, Window};
use gpui_component::IndexPath;
use gpui_component::input::InputState;
use gpui_component::select::SelectState;
use moorline_api::ids::{ForwardId, HostId};
use rust_i18n::t;

pub(super) type HostSelect = SelectState<Vec<Choice<HostId>>>;

/// The "new forward" form's inputs.
pub(super) struct FormInputs {
    pub host: Entity<HostSelect>,
    pub kind: ForwardType,
    pub bind_addr: Entity<InputState>,
    pub bind_port: Entity<InputState>,
    pub target_host: Entity<InputState>,
    pub target_port: Entity<InputState>,
    pub label: Entity<InputState>,
    pub auto_start: bool,
    pub save: bool,
    pub errors: Vec<ForwardField>,
    /// A submit is on its way: a second click or Ctrl+S does not save the forward twice.
    pub submitting: bool,
}

impl ForwardsPanel {
    pub(super) fn open_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choices: Vec<Choice<HostId>> = sorted_hosts(&self.hosts)
            .into_iter()
            .map(|host| Choice::new(host.id, host_title(host)))
            .collect();
        let selected = self
            .host
            .and_then(|host| choices.iter().position(|c| c.value == host))
            .map(IndexPath::new);
        let input = |placeholder: String, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
        };
        let form = FormInputs {
            host: cx.new(|cx| SelectState::new(choices, selected, window, cx)),
            kind: ForwardType::Local,
            bind_addr: input(DEFAULT_BIND_ADDR.to_owned(), window, cx),
            bind_port: input(t!("forwards.port_placeholder").into_owned(), window, cx),
            target_host: input(
                t!("forwards.target_host_placeholder").into_owned(),
                window,
                cx,
            ),
            target_port: input(t!("forwards.port_placeholder").into_owned(), window, cx),
            label: input(t!("forwards.label_placeholder").into_owned(), window, cx),
            auto_start: false,
            save: true,
            errors: Vec::new(),
            submitting: false,
        };
        form.bind_port
            .update(cx, |input, cx| input.focus(window, cx));
        self.form = Some(form);
        self.notice = None;
        cx.notify();
    }

    pub(super) fn close_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.form = None;
        self.confirm_delete = None;
        window.focus(&self.list_focus, cx);
        cx.notify();
    }

    /// Checks the form, then saves and/or starts the forward.
    pub(super) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_mut().filter(|form| !form.submitting) else {
            return;
        };
        let text =
            |input: &Entity<InputState>, cx: &Context<Self>| input.read(cx).value().to_string();
        let typed = ForwardForm {
            host: form.host.read(cx).selected_value().copied(),
            kind: form.kind,
            bind_addr: text(&form.bind_addr, cx),
            bind_port: text(&form.bind_port, cx),
            target_host: text(&form.target_host, cx),
            target_port: text(&form.target_port, cx),
            label: text(&form.label, cx),
            auto_start: form.auto_start && form.save,
        };
        let spec = match typed.to_spec() {
            Ok(spec) => spec,
            Err(errors) => {
                form.errors = errors;
                cx.notify();
                return;
            }
        };
        let save = form.save;
        form.submitting = true;
        let (store, forwards) = (self.core.hosts.clone(), self.core.forwards.clone());
        self.runtime.run_in(
            window,
            cx,
            async move {
                if save {
                    store.upsert_forward(ForwardId::new(), spec.clone()).await?;
                }
                forwards.open(spec).await.map(drop)
            },
            |this, result, window, cx| {
                match result {
                    Ok(()) => this.close_form(window, cx),
                    Err(error) => {
                        this.notice = Some(Notice::error(&error));
                        if let Some(form) = this.form.as_mut() {
                            form.submitting = false;
                        }
                    }
                }
                this.reload(cx);
            },
        );
    }
}
