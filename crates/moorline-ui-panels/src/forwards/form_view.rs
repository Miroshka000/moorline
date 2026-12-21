//! The "new forward" form: its inputs, opening, closing and submitting it.

use super::form::{DEFAULT_BIND_ADDR, ForwardField, ForwardForm, ForwardType};
use super::start::{StartError, start_forward};
use super::view::ForwardsPanel;
use crate::common::{Choice, Notice, host_title, sorted_hosts};
use gpui::{AppContext as _, Context, Entity, Window};
use gpui_component::IndexPath;
use gpui_component::input::InputState;
use gpui_component::select::SelectState;
use moorline_api::KResult;
use moorline_api::ids::{ForwardId, HostId};
use rust_i18n::t;

pub(super) type HostSelect = SelectState<Vec<Choice<HostId>>>;

/// What a submit came to once the forward was saved.
type Started = Result<(), StartError>;

/// The "new forward" form's inputs.
pub(super) struct FormInputs {
    /// The id the forward is saved under: trying again after a failed start updates the same
    /// saved forward instead of adding a second one.
    pub id: ForwardId,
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

impl FormInputs {
    /// An empty form; `host` is chosen if it is one of `hosts`.
    fn new(
        hosts: Vec<Choice<HostId>>,
        host: Option<HostId>,
        window: &mut Window,
        cx: &mut Context<ForwardsPanel>,
    ) -> Self {
        let selected = host
            .and_then(|host| hosts.iter().position(|c| c.value == host))
            .map(IndexPath::new);
        let mut input =
            |placeholder: String| cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let port = || t!("forwards.port_placeholder").into_owned();
        Self {
            id: ForwardId::new(),
            bind_addr: input(DEFAULT_BIND_ADDR.to_owned()),
            bind_port: input(port()),
            target_host: input(t!("forwards.target_host_placeholder").into_owned()),
            target_port: input(port()),
            label: input(t!("forwards.label_placeholder").into_owned()),
            host: cx.new(|cx| SelectState::new(hosts, selected, window, cx)),
            kind: ForwardType::Local,
            auto_start: false,
            save: true,
            errors: Vec::new(),
            submitting: false,
        }
    }
}

impl ForwardsPanel {
    pub(super) fn open_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let hosts: Vec<Choice<HostId>> = sorted_hosts(&self.hosts)
            .into_iter()
            .map(|host| Choice::new(host.id, host_title(host)))
            .collect();
        let form = FormInputs::new(hosts, self.host, window, cx);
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

    /// Checks the form, then saves (under the form's own id) and starts the forward.
    pub(super) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(typed) = self.typed(cx) else {
            return;
        };
        let Some(form) = self.form.as_mut() else {
            return;
        };
        let spec = match typed.to_spec() {
            Ok(spec) => spec,
            Err(errors) => {
                form.errors = errors;
                cx.notify();
                return;
            }
        };
        form.errors.clear();
        form.submitting = true;
        let (id, save) = (form.id, form.save);
        let core = self.core.clone();
        let work = async move {
            if save {
                core.hosts.upsert_forward(id, spec.clone()).await?;
            }
            Ok(start_forward(&core, save.then_some(id), None, spec).await)
        };
        self.runtime
            .run_in(window, cx, work, |this, result, window, cx| {
                this.submitted(result, window, cx)
            });
        cx.notify();
    }

    /// What the form holds, unless it is on its way already.
    fn typed(&self, cx: &Context<Self>) -> Option<ForwardForm> {
        let form = self.form.as_ref().filter(|form| !form.submitting)?;
        let text = |input: &Entity<InputState>| input.read(cx).value().to_string();
        Some(ForwardForm {
            host: form.host.read(cx).selected_value().copied(),
            kind: form.kind,
            bind_addr: text(&form.bind_addr),
            bind_port: text(&form.bind_port),
            target_host: text(&form.target_host),
            target_port: text(&form.target_port),
            label: text(&form.label),
            auto_start: form.auto_start && form.save,
        })
    }

    /// Closes the form once the forward runs; keeps it open with the error otherwise.
    fn submitted(&mut self, result: KResult<Started>, window: &mut Window, cx: &mut Context<Self>) {
        let failure = match result {
            Ok(Ok(())) => None,
            Ok(Err(error)) => Some(error.notice()),
            Err(error) => Some(Notice::error(&error)),
        };
        match failure {
            None => self.close_form(window, cx),
            Some(notice) => {
                self.notice = Some(notice);
                if let Some(form) = self.form.as_mut() {
                    form.submitting = false;
                }
            }
        }
        self.reload(cx);
    }
}
