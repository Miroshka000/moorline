use super::{DIALOG_WIDTH, ReplySlot};
use crate::approvals::escape_hidden;
use gpui::{
    App, AppContext as _, Entity, InteractiveElement as _, IntoElement, ParentElement, Styled,
    Window, div, px,
};
use gpui_component::WindowExt as _;
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::dialog::DialogFooter;
use gpui_component::input::{Input, InputState};
use gpui_component::{ActiveTheme as _, v_flex};
use moorline_api::interact::PromptQuestion;
use moorline_api::secret::Secret;
use rust_i18n::t;
use std::rc::Rc;

type PromptSlot = Rc<ReplySlot<Option<Vec<Secret>>>>;

/// A password, passphrase or keyboard-interactive question: one field per prompt (masked unless
/// the server asked to echo), "cancel" and "submit" (`prompt-cancel`, `prompt-submit`; fields
/// are `prompt-field-<n>` in tests). The first field has the keyboard.
pub fn prompt_dialog(
    question: PromptQuestion,
    host_label: String,
    slot: PromptSlot,
    window: &mut Window,
    cx: &mut App,
) {
    let fields: Vec<(String, Entity<InputState>)> = question
        .prompts
        .iter()
        .map(|(text, echo)| {
            let input = cx.new(|cx| InputState::new(window, cx).masked(!echo));
            (escape_hidden(text), input)
        })
        .collect();
    let first = fields.first().map(|(_, input)| input.clone());
    let title = if question.name.trim().is_empty() {
        t!("prompt.title", host = escape_hidden(&host_label)).into_owned()
    } else {
        escape_hidden(&question.name)
    };
    let id = window.open_dialog(cx, {
        let slot = Rc::clone(&slot);
        move |dialog, _, cx| {
            let inputs: Vec<Entity<InputState>> = fields.iter().map(|(_, i)| i.clone()).collect();
            let close = Rc::clone(&slot);
            dialog
                .title(title.clone())
                .w(px(DIALOG_WIDTH))
                .overlay_closable(false)
                .child(prompt_body(&question, &fields, cx))
                .footer(prompt_footer(&inputs, &slot))
                .on_close(move |_, window, cx| close.finish(window, cx))
        }
    });
    slot.set_dialog(id);
    if let Some(input) = first {
        input.update(cx, |input, cx| input.focus(window, cx));
    }
}

/// Instructions, the labelled fields and who asked.
fn prompt_body(
    question: &PromptQuestion,
    fields: &[(String, Entity<InputState>)],
    cx: &App,
) -> impl IntoElement {
    let muted = cx.theme().muted_foreground;
    let instructions = escape_hidden(&question.instructions);
    let mut body = v_flex().gap_2().text_sm();
    if !instructions.is_empty() {
        body = body.child(div().child(instructions));
    }
    for (index, (label, input)) in fields.iter().enumerate() {
        body = body.child(
            v_flex()
                .gap_1()
                .child(div().text_color(muted).child(label.clone()))
                .child(
                    div()
                        .debug_selector(move || format!("prompt-field-{index}"))
                        .child(Input::new(input)),
                ),
        );
    }
    if let Some(client) = &question.initiator {
        let asked = t!("questions.asked_by_agent", client = escape_hidden(client));
        body = body.child(div().text_color(muted).child(asked.into_owned()));
    }
    body
}

fn prompt_footer(inputs: &[Entity<InputState>], slot: &PromptSlot) -> impl IntoElement {
    let submit = {
        let (slot, inputs) = (Rc::clone(slot), inputs.to_vec());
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
        let (slot, inputs) = (Rc::clone(slot), inputs.to_vec());
        Button::new("prompt-cancel")
            .debug_selector(|| "prompt-cancel".to_owned())
            .label(t!("prompt.cancel").into_owned())
            .on_click(move |_, window, cx| {
                drop(take_answers(&inputs, window, cx));
                slot.answer(None, window, cx);
            })
    };
    DialogFooter::new().child(cancel).child(submit)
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
