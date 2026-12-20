//! The bar a question is shown in: what it says, the escaped text it is about, its buttons.

use super::TerminalView;
use super::prompt::{Prompt, PromptAnswer};
use crate::display_text::escape_for_display;
use crate::links::LinkTarget;
use crate::paste::PasteText;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Styled, div, prelude::FluentBuilder as _,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::{ActiveTheme, Sizable, h_flex, v_flex};
use rust_i18n::t;

/// Characters of a clipboard write shown in the question.
const CLIPBOARD_PREVIEW_CHARS: usize = 160;

/// One button of a question.
#[derive(Debug, Clone, PartialEq, Eq)]
struct AnswerButton {
    id: &'static str,
    label: String,
    answer: PromptAnswer,
    /// The main answer: highlighted, and focused when the question takes the focus.
    primary: bool,
}

fn button(
    id: &'static str,
    label: impl ToString,
    answer: PromptAnswer,
    primary: bool,
) -> AnswerButton {
    AnswerButton {
        id,
        label: label.to_string(),
        answer,
        primary,
    }
}

/// What a question says.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Question {
    message: String,
    /// Lines shown under the message (escaped remote text, a preview).
    details: Vec<String>,
    buttons: Vec<AnswerButton>,
}

fn question(prompt: &Prompt) -> Question {
    match prompt {
        Prompt::Paste(text) => paste_question(text),
        Prompt::Clipboard { text, .. } => Question {
            message: t!("clipboard.question", count = text.chars().count()).to_string(),
            details: vec![escape_for_display(text, CLIPBOARD_PREVIEW_CHARS)],
            buttons: vec![
                button(
                    "clip-allow",
                    t!("clipboard.allow"),
                    PromptAnswer::Accept,
                    false,
                ),
                button(
                    "clip-always",
                    t!("clipboard.always"),
                    PromptAnswer::AcceptAlways,
                    false,
                ),
                button(
                    "clip-deny",
                    t!("clipboard.deny"),
                    PromptAnswer::Dismiss,
                    false,
                ),
            ],
        },
        Prompt::Link(target) => link_question(target),
    }
}

fn paste_question(text: &PasteText) -> Question {
    let (mut details, more) = text.preview();
    if more > 0 {
        details.push(t!("paste.more", count = more).to_string());
    }
    Question {
        message: t!("paste.question").to_string(),
        details,
        buttons: vec![
            button(
                "paste-accept",
                t!("paste.accept"),
                PromptAnswer::Accept,
                true,
            ),
            button(
                "paste-cancel",
                t!("common.cancel"),
                PromptAnswer::Dismiss,
                false,
            ),
        ],
    }
}

fn link_question(target: &LinkTarget) -> Question {
    let copy = button("link-copy", t!("link.copy"), PromptAnswer::Copy, false);
    if target.openable_url().is_none() {
        return Question {
            message: t!("link.blocked").to_string(),
            details: vec![target.display()],
            buttons: vec![
                copy,
                button(
                    "link-close",
                    t!("common.close"),
                    PromptAnswer::Dismiss,
                    true,
                ),
            ],
        };
    }
    Question {
        message: t!("link.question").to_string(),
        details: vec![target.display()],
        buttons: vec![
            button("link-open", t!("link.open"), PromptAnswer::Accept, true),
            copy,
            button(
                "link-cancel",
                t!("common.cancel"),
                PromptAnswer::Dismiss,
                false,
            ),
        ],
    }
}

impl TerminalView {
    pub(super) fn render_prompt(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Question {
            message,
            details,
            buttons,
        } = question(self.prompt.as_ref()?);
        let buttons: Vec<AnyElement> = buttons
            .into_iter()
            .map(|b| self.answer_button(b, cx))
            .collect();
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
                .children(details.into_iter().map(|line| {
                    div()
                        .font_family(theme.mono_font_family.clone())
                        .text_color(theme.muted_foreground)
                        .child(line)
                }))
                .child(h_flex().gap_2().pt_1().children(buttons))
                .into_any_element(),
        )
    }

    fn answer_button(&self, spec: AnswerButton, cx: &mut Context<Self>) -> AnyElement {
        let answer = spec.answer;
        Button::new(spec.id)
            .label(spec.label)
            .small()
            .when(spec.primary, |b| {
                b.primary().track_focus(&self.prompt_focus)
            })
            .when(!spec.primary, |b| b.outline())
            .on_click(cx.listener(move |this, _, window, cx| {
                this.answer_prompt(answer, window, cx);
            }))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::links::LinkSource;

    fn answers(question: &Question) -> Vec<(PromptAnswer, bool)> {
        question
            .buttons
            .iter()
            .map(|b| (b.answer, b.primary))
            .collect()
    }

    #[test]
    fn links_that_cannot_open_offer_only_copy_and_close() {
        let open = link_question(&LinkTarget::new(
            "https://example.com",
            LinkSource::Hyperlink,
        ));
        assert_eq!(
            answers(&open),
            vec![
                (PromptAnswer::Accept, true),
                (PromptAnswer::Copy, false),
                (PromptAnswer::Dismiss, false)
            ]
        );
        let blocked = link_question(&LinkTarget::new(
            "file:///etc/passwd",
            LinkSource::Hyperlink,
        ));
        assert_eq!(
            answers(&blocked),
            vec![(PromptAnswer::Copy, false), (PromptAnswer::Dismiss, true)]
        );
        assert_eq!(blocked.details, vec!["file:///etc/passwd".to_owned()]);
    }

    #[test]
    fn remote_text_is_escaped_and_the_remote_question_has_no_default() {
        let prompt = Prompt::Clipboard {
            text: "x\u{202e}y\n".to_owned(),
            _expires: gpui::Task::ready(()),
        };
        let asked = question(&prompt);
        assert_eq!(asked.details, vec!["x\\u{202e}y\\n".to_owned()]);
        assert!(asked.buttons.iter().all(|b| !b.primary));
    }

    #[test]
    fn long_pastes_say_how_many_lines_are_not_shown() {
        let asked = paste_question(&PasteText::new("1\n2\n3\n4\n5\n"));
        assert_eq!(asked.details.len(), 4);
        assert!(asked.details[3].contains('2'), "{:?}", asked.details);
    }
}
