//! Questions shown over the bottom of the terminal (never a modal): a multi-line paste, a
//! clipboard write the remote asked for, a link to open. Questions the user caused take the
//! focus so Enter answers them; a question from the remote never does, so typing into the shell
//! cannot answer it by accident.

use super::TerminalView;
use crate::actions::ConfirmPrompt;
use crate::links::LinkTarget;
use crate::paste::PasteText;
use gpui::{ClipboardItem, Context, Task, Window};
use std::time::Duration;

/// A question from the remote without an answer goes away (denied) after this.
const REMOTE_PROMPT_TIMEOUT: Duration = Duration::from_secs(30);

pub(super) enum Prompt {
    /// Multi-line text the shell would run line by line.
    Paste(PasteText),
    /// OSC 52 from the remote; dropping `_expires` (with the question) stops its timer, which
    /// otherwise denies it after a while.
    Clipboard { text: String, _expires: Task<()> },
    /// A link to open after the user saw where it goes.
    Link(LinkTarget),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PromptAnswer {
    Accept,
    /// Accept, and stop asking in this terminal (clipboard writes).
    AcceptAlways,
    Copy,
    Dismiss,
}

impl TerminalView {
    pub(super) fn show_prompt(
        &mut self,
        prompt: Prompt,
        take_focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.prompt = Some(prompt);
        if take_focus {
            window.focus(&self.prompt_focus, cx);
        }
        cx.notify();
    }

    /// A timer that dismisses the remote's question when nobody answers.
    pub(super) fn expire_remote_prompt(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(REMOTE_PROMPT_TIMEOUT).await;
            let update = this.update_in(cx, |this, window, cx| {
                if matches!(this.prompt, Some(Prompt::Clipboard { .. })) {
                    this.answer_prompt(PromptAnswer::Dismiss, window, cx);
                }
            });
            if update.is_err() {
                tracing::debug!("terminal closed before its clipboard question expired");
            }
        })
    }

    pub(super) fn answer_prompt(
        &mut self,
        answer: PromptAnswer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(prompt) = self.prompt.take() else {
            return;
        };
        match (prompt, answer) {
            (Prompt::Paste(text), PromptAnswer::Accept) => self.write_paste(&text, cx),
            (Prompt::Clipboard { text, .. }, PromptAnswer::Accept) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
            (Prompt::Clipboard { text, .. }, PromptAnswer::AcceptAlways) => {
                self.clipboard_allowed = true;
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
            (Prompt::Link(target), PromptAnswer::Accept) => {
                if let Some(url) = target.openable_url() {
                    cx.open_url(url);
                }
            }
            (Prompt::Link(target), PromptAnswer::Copy) => {
                let text = target
                    .openable_url()
                    .map_or_else(|| target.display(), str::to_owned);
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
            _ => {}
        }
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    /// The confirm chord (Ctrl+Shift+Enter, Cmd+Enter) accepts the open question: the keyboard
    /// way to answer, including the remote's questions, which plain typing never answers.
    pub(super) fn confirm_prompt(
        &mut self,
        _: &ConfirmPrompt,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.answer_prompt(PromptAnswer::Accept, window, cx);
    }
}
