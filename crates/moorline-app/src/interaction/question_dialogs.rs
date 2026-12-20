use super::{Question, QuestionDesk};
use crate::approvals::escape_hidden;
use gpui::{
    App, AppContext as _, ClickEvent, Entity, InteractiveElement as _, IntoElement, ParentElement,
    Styled, WeakEntity, Window, div,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::dialog::{DialogFooter, DialogId};
use gpui_component::input::{Input, InputState};
use gpui_component::{ActiveTheme as _, WindowExt as _, v_flex};
use moorline_api::interact::{
    AgentSignDecision, AgentSignQuestion, HostKeyDecision, HostKeyQuestion, PromptQuestion,
};
use moorline_api::secret::Secret;
use rust_i18n::t;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use tokio::sync::oneshot;

/// Width of the question dialogs.
const DIALOG_WIDTH: f32 = 520.;
/// "Allow for N minutes" on a forwarded-agent signature.
const SIGNATURE_GRANT_MINUTES: u32 = 10;

/// The reply of the question on screen. The value goes out once; closing the dialog any other
/// way drops the reply, which the broker turns into the safe answer.
struct ReplySlot<T> {
    reply: RefCell<Option<oneshot::Sender<T>>>,
    dialog: Cell<Option<DialogId>>,
    finished: Cell<bool>,
    desk: WeakEntity<QuestionDesk>,
}

impl<T: 'static> ReplySlot<T> {
    fn new(reply: oneshot::Sender<T>, desk: WeakEntity<QuestionDesk>) -> Rc<Self> {
        Rc::new(Self {
            reply: RefCell::new(Some(reply)),
            dialog: Cell::new(None),
            finished: Cell::new(false),
            desk,
        })
    }

    /// A button: send the answer and close this dialog.
    fn answer(&self, value: T, window: &mut Window, cx: &mut App) {
        if let Some(reply) = self.reply.borrow_mut().take() {
            // The asking side may have given up (timeout): nothing waits for the answer then.
            let _gone = reply.send(value);
        }
        if let Some(id) = self.dialog.get() {
            window.close_dialog_by_id(id, cx);
        }
        self.finish(window, cx);
    }

    /// The dialog is gone: unanswered questions get the safe answer, the next one shows.
    fn finish(&self, window: &mut Window, cx: &mut App) {
        if self.finished.replace(true) {
            return;
        }
        drop(self.reply.borrow_mut().take());
        let desk = self.desk.clone();
        window.defer(cx, move |window, cx| {
            let _gone = desk.update(cx, |desk, cx| desk.closed(window, cx));
        });
    }
}

/// Opens the dialog for `question`; `host_label` names the host it is about.
pub fn open_question_dialog(
    question: Question,
    host_label: String,
    desk: WeakEntity<QuestionDesk>,
    window: &mut Window,
    cx: &mut App,
) {
    match question {
        Question::HostKey { question, reply } => {
            host_key_dialog(
                question,
                host_label,
                ReplySlot::new(reply, desk),
                window,
                cx,
            );
        }
        Question::Prompt { question, reply } => {
            prompt_dialog(
                question,
                host_label,
                ReplySlot::new(reply, desk),
                window,
                cx,
            );
        }
        Question::AgentSignature { question, reply } => {
            signature_dialog(
                question,
                host_label,
                ReplySlot::new(reply, desk),
                window,
                cx,
            );
        }
    }
}

fn button<T: Copy + 'static>(
    id: &'static str,
    label: String,
    value: T,
    slot: &Rc<ReplySlot<T>>,
) -> Button {
    let slot = Rc::clone(slot);
    Button::new(id)
        .debug_selector(|| id.to_owned())
        .label(label)
        .on_click(move |_: &ClickEvent, window, cx| slot.answer(value, window, cx))
}

fn host_key_dialog(
    question: HostKeyQuestion,
    host_label: String,
    slot: Rc<ReplySlot<HostKeyDecision>>,
    window: &mut Window,
    cx: &mut App,
) {
    let changed = question.changed_from.is_some();
    let title = if changed {
        t!("host_key.changed_title", host = escape_hidden(&host_label))
    } else {
        t!("host_key.new_title", host = escape_hidden(&host_label))
    }
    .into_owned();
    let close_slot = Rc::clone(&slot);
    let id = window.open_dialog(cx, {
        let slot = Rc::clone(&slot);
        move |dialog, _, cx| {
            let theme = cx.theme();
            let muted = theme.muted_foreground;
            let mut body = v_flex()
                .gap_2()
                .text_sm()
                .child(field(
                    t!("host_key.endpoint").into_owned(),
                    escape_hidden(&question.endpoint),
                    muted,
                ))
                .child(field(
                    t!("host_key.key_type").into_owned(),
                    escape_hidden(&question.key_type),
                    muted,
                ))
                .child(field(
                    t!("host_key.fingerprint").into_owned(),
                    escape_hidden(&question.fingerprint),
                    muted,
                ));
            if let Some(old) = &question.changed_from {
                body = body
                    .child(field(
                        t!("host_key.previous").into_owned(),
                        escape_hidden(old),
                        muted,
                    ))
                    .child(
                        div()
                            .text_color(theme.danger)
                            .child(t!("host_key.changed_warning").into_owned()),
                    );
            }
            if let Some(client) = &question.initiator {
                body = body.child(div().text_color(theme.muted_foreground).child(
                    t!("questions.asked_by_agent", client = escape_hidden(client)).into_owned(),
                ));
            }
            let trust = button(
                "host-key-trust",
                t!("host_key.trust").into_owned(),
                HostKeyDecision::TrustAndSave,
                &slot,
            );
            let once = button(
                "host-key-once",
                t!("host_key.once").into_owned(),
                HostKeyDecision::TrustOnce,
                &slot,
            );
            let reject = button(
                "host-key-reject",
                t!("host_key.reject").into_owned(),
                HostKeyDecision::Reject,
                &slot,
            );
            // A changed key is the dangerous case: rejecting is the prominent answer.
            let (trust, reject) = if changed {
                (trust.danger(), reject.primary())
            } else {
                (trust.primary(), reject)
            };
            dialog
                .title(title.clone())
                .w(gpui::px(DIALOG_WIDTH))
                .keyboard(true)
                .overlay_closable(false)
                .child(body)
                .footer(DialogFooter::new().child(reject).child(once).child(trust))
                .on_close({
                    let slot = Rc::clone(&close_slot);
                    move |_, window, cx| slot.finish(window, cx)
                })
        }
    });
    slot.dialog.set(Some(id));
}

fn prompt_dialog(
    question: PromptQuestion,
    host_label: String,
    slot: Rc<ReplySlot<Option<Vec<Secret>>>>,
    window: &mut Window,
    cx: &mut App,
) {
    let inputs: Vec<(String, Entity<InputState>)> = question
        .prompts
        .iter()
        .map(|(text, echo)| {
            let input = cx.new(|cx| InputState::new(window, cx).masked(!echo));
            (escape_hidden(text), input)
        })
        .collect();
    let first = inputs.first().map(|(_, input)| input.clone());
    let title = if question.name.trim().is_empty() {
        t!("prompt.title", host = escape_hidden(&host_label)).into_owned()
    } else {
        escape_hidden(&question.name)
    };
    let instructions = escape_hidden(&question.instructions);
    let initiator = question.initiator.clone();
    let close_slot = Rc::clone(&slot);
    let submit_inputs: Vec<Entity<InputState>> = inputs.iter().map(|(_, i)| i.clone()).collect();
    let id = window.open_dialog(cx, {
        let slot = Rc::clone(&slot);
        move |dialog, _, cx| {
            let theme = cx.theme();
            let mut body = v_flex().gap_2().text_sm();
            if !instructions.is_empty() {
                body = body.child(div().child(instructions.clone()));
            }
            for (label, input) in &inputs {
                body = body.child(
                    v_flex()
                        .gap_1()
                        .child(
                            div()
                                .text_color(theme.muted_foreground)
                                .child(label.clone()),
                        )
                        .child(Input::new(input)),
                );
            }
            if let Some(client) = &initiator {
                body = body.child(div().text_color(theme.muted_foreground).child(
                    t!("questions.asked_by_agent", client = escape_hidden(client)).into_owned(),
                ));
            }
            let submit = {
                let slot = Rc::clone(&slot);
                let inputs = submit_inputs.clone();
                Button::new("prompt-submit")
                    .debug_selector(|| "prompt-submit".to_owned())
                    .label(t!("prompt.submit").into_owned())
                    .primary()
                    .on_click(move |_, window, cx| {
                        let answers = take_answers(&inputs, window, cx);
                        slot.answer(Some(answers), window, cx);
                    })
            };
            let cancel = {
                let slot = Rc::clone(&slot);
                let inputs = submit_inputs.clone();
                Button::new("prompt-cancel")
                    .debug_selector(|| "prompt-cancel".to_owned())
                    .label(t!("prompt.cancel").into_owned())
                    .on_click(move |_, window, cx| {
                        drop(take_answers(&inputs, window, cx));
                        slot.answer(None, window, cx);
                    })
            };
            dialog
                .title(title.clone())
                .w(gpui::px(DIALOG_WIDTH))
                .overlay_closable(false)
                .child(body)
                .footer(DialogFooter::new().child(cancel).child(submit))
                .on_close({
                    let slot = Rc::clone(&close_slot);
                    move |_, window, cx| slot.finish(window, cx)
                })
        }
    });
    slot.dialog.set(Some(id));
    if let Some(input) = first {
        input.update(cx, |input, cx| input.focus(window, cx));
    }
}

/// The typed answers as secrets; the fields are emptied so the text does not stay in the UI.
fn take_answers(inputs: &[Entity<InputState>], window: &mut Window, cx: &mut App) -> Vec<Secret> {
    inputs
        .iter()
        .map(|input| {
            input.update(cx, |input, cx| {
                let value = Secret::new(input.value().to_string());
                input.set_value("", window, cx);
                value
            })
        })
        .collect()
}

fn signature_dialog(
    question: AgentSignQuestion,
    host_label: String,
    slot: Rc<ReplySlot<AgentSignDecision>>,
    window: &mut Window,
    cx: &mut App,
) {
    let title = t!("signature.title", host = escape_hidden(&host_label)).into_owned();
    let close_slot = Rc::clone(&slot);
    let id = window.open_dialog(cx, {
        let slot = Rc::clone(&slot);
        move |dialog, _, cx| {
            let theme = cx.theme();
            let destination = question.destination.as_deref().map_or_else(
                || t!("signature.unknown_destination").into_owned(),
                escape_hidden,
            );
            let mut body = v_flex()
                .gap_2()
                .text_sm()
                .child(field(
                    t!("signature.key").into_owned(),
                    format!(
                        "{} ({})",
                        escape_hidden(&question.key_label),
                        escape_hidden(&question.key_fingerprint)
                    ),
                    theme.muted_foreground,
                ))
                .child(field(
                    t!("signature.destination").into_owned(),
                    destination,
                    theme.muted_foreground,
                ));
            if question.agent_can_exec {
                body = body.child(
                    div()
                        .text_color(theme.warning)
                        .child(t!("signature.agents_on_host").into_owned()),
                );
            }
            let allow = button(
                "signature-allow",
                t!("signature.allow").into_owned(),
                AgentSignDecision::Allow,
                &slot,
            )
            .primary();
            let allow_for = button(
                "signature-allow-for",
                t!("signature.allow_for", minutes = SIGNATURE_GRANT_MINUTES).into_owned(),
                AgentSignDecision::AllowFor {
                    minutes: SIGNATURE_GRANT_MINUTES,
                },
                &slot,
            );
            let deny = button(
                "signature-deny",
                t!("signature.deny").into_owned(),
                AgentSignDecision::Deny,
                &slot,
            );
            dialog
                .title(title.clone())
                .w(gpui::px(DIALOG_WIDTH))
                .overlay_closable(false)
                .child(body)
                .footer(
                    DialogFooter::new()
                        .child(deny)
                        .child(allow_for)
                        .child(allow),
                )
                .on_close({
                    let slot = Rc::clone(&close_slot);
                    move |_, window, cx| slot.finish(window, cx)
                })
        }
    });
    slot.dialog.set(Some(id));
}

fn field(label: String, value: String, muted: gpui::Hsla) -> impl IntoElement {
    v_flex()
        .child(div().text_xs().text_color(muted).child(label))
        .child(div().child(value))
}
