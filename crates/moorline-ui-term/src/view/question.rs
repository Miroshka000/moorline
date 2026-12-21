//! What a question over the terminal says: the message, the escaped text it is about and its
//! answers.

use super::prompt::{Prompt, PromptAnswer};
use crate::display_text::escape_for_display;
use crate::links::LinkTarget;
use crate::paste::PasteText;
use rust_i18n::t;

/// Characters of a clipboard write shown in the question.
const CLIPBOARD_PREVIEW_CHARS: usize = 160;

/// One button of a question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AnswerButton {
    pub id: &'static str,
    pub label: String,
    pub answer: PromptAnswer,
    /// The main answer: highlighted, and focused when the question takes the focus.
    pub primary: bool,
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
pub(super) struct Question {
    pub message: String,
    /// Lines shown under the message (escaped remote text, a preview).
    pub details: Vec<String>,
    pub buttons: Vec<AnswerButton>,
}

impl Question {
    pub(super) fn of(prompt: &Prompt) -> Self {
        match prompt {
            Prompt::Paste(text) => paste_question(text),
            Prompt::Clipboard { text, .. } => clipboard_question(text),
            Prompt::Link(target) => link_question(target),
        }
    }
}

/// The remote's question has no default answer: nothing it can make the user press by
/// accident.
fn clipboard_question(text: &str) -> Question {
    Question {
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
            armed_at: std::time::Instant::now(),
            _timers: gpui::Task::ready(()),
        };
        let asked = Question::of(&prompt);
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
