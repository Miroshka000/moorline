//! The bar a question is shown in, over the bottom of the terminal: what it says, the escaped
//! text it is about, its buttons. Escape answers "no" while the bar has the focus; the answer
//! chords work from the grid too (their bindings show in the button tooltips).

use super::TerminalView;
use super::prompt::PromptAnswer;
use super::question::{AnswerButton, Question};
use crate::actions::{ConfirmPrompt, DismissPrompt, TERMINAL_VIEW_CONTEXT};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Styled, div, prelude::FluentBuilder as _,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::{ActiveTheme, Disableable, Sizable, h_flex, v_flex};

impl TerminalView {
    pub(super) fn render_prompt(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Question {
            message,
            details,
            buttons,
        } = Question::of(self.prompt.as_ref()?);
        let buttons: Vec<AnyElement> = buttons
            .into_iter()
            .map(|b| self.answer_button(b, cx))
            .collect();
        let details = Self::prompt_details(details, cx);
        let theme = cx.theme();
        Some(
            v_flex()
                .id("terminal-prompt")
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .gap_1()
                .px_3()
                .py_2()
                .bg(theme.popover)
                .text_color(theme.popover_foreground)
                .border_t_1()
                .border_color(theme.border)
                .text_sm()
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        this.answer_prompt(PromptAnswer::Dismiss, window, cx);
                    }
                }))
                .child(div().font_weight(FontWeight::MEDIUM).child(message))
                .children(details)
                .child(h_flex().gap_2().pt_1().children(buttons))
                .into_any_element(),
        )
    }

    /// The remote text and previews under the message, in the terminal font.
    fn prompt_details(details: Vec<String>, cx: &Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme();
        details
            .into_iter()
            .map(|line| {
                div()
                    .font_family(theme.mono_font_family.clone())
                    .text_color(theme.muted_foreground)
                    .child(line)
                    .into_any_element()
            })
            .collect()
    }

    /// A button of the question; a "yes" to the remote waits (disabled) until it arms.
    fn answer_button(&self, spec: AnswerButton, cx: &mut Context<Self>) -> AnyElement {
        let answer = spec.answer;
        let context = Some(TERMINAL_VIEW_CONTEXT);
        Button::new(spec.id)
            .label(spec.label.clone())
            .small()
            .disabled(self.too_early(answer, cx))
            .when(spec.primary, |b| {
                b.primary().track_focus(&self.prompt_focus)
            })
            .when(!spec.primary, |b| b.outline())
            .when(answer == PromptAnswer::Accept, |b| {
                b.tooltip_with_action(spec.label.clone(), &ConfirmPrompt, context)
            })
            .when(answer == PromptAnswer::Dismiss, |b| {
                b.tooltip_with_action(spec.label.clone(), &DismissPrompt, context)
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.answer_prompt(answer, window, cx);
            }))
            .into_any_element()
    }
}
