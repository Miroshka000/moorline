//! Questions shown over the bottom of the terminal (never a modal): a multi-line paste, a
//! clipboard write the remote asked for, a link to open. Questions the user caused take the
//! focus so Enter answers them; a question from the remote never does, so typing into the shell
//! cannot answer it by accident.

use super::TerminalView;
use crate::actions::{ConfirmPrompt, DismissPrompt};
use crate::links::LinkTarget;
use crate::paste::PasteText;
use gpui::{App, ClipboardItem, Context, Task, Window};
use std::time::{Duration, Instant};

/// A question from the remote without an answer goes away (denied) after this.
const REMOTE_PROMPT_TIMEOUT: Duration = Duration::from_secs(30);
/// A question from the remote takes a "yes" only after it has been on screen this long: a
/// double click or a repeated chord meant for the question before cannot accept the one that
/// the remote put in its place.
pub(super) const REMOTE_PROMPT_ARM_DELAY: Duration = Duration::from_millis(600);

pub(super) enum Prompt {
    /// Multi-line text the shell would run line by line.
    Paste(PasteText),
    /// OSC 52 from the remote, allowed no sooner than `armed_at`. Dropping `_timers` (with the
    /// question) stops them: one redraws when the question arms, one denies it after a while.
    Clipboard {
        text: String,
        armed_at: Instant,
        _timers: Task<()>,
    },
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

    /// Timers of the remote's question: a redraw when its "yes" starts to work, and "no" when
    /// nobody answers.
    pub(super) fn remote_prompt_timers(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(REMOTE_PROMPT_ARM_DELAY)
                .await;
            if this.update(cx, |_, cx| cx.notify()).is_err() {
                return;
            }
            let rest = REMOTE_PROMPT_TIMEOUT.saturating_sub(REMOTE_PROMPT_ARM_DELAY);
            cx.background_executor().timer(rest).await;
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

    /// Whether `answer` would be a "yes" to a remote question that is not armed yet.
    pub(super) fn too_early(&self, answer: PromptAnswer, cx: &App) -> bool {
        let yes = matches!(answer, PromptAnswer::Accept | PromptAnswer::AcceptAlways);
        yes && matches!(&self.prompt, Some(Prompt::Clipboard { armed_at, .. })
            if cx.background_executor().now() < *armed_at)
    }

    pub(super) fn answer_prompt(
        &mut self,
        answer: PromptAnswer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.too_early(answer, cx) {
            tracing::debug!("a remote question was answered before it armed");
            return;
        }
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
    /// Without a question the chord goes on to the shell.
    pub(super) fn confirm_prompt(
        &mut self,
        _: &ConfirmPrompt,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.answer_by_key(PromptAnswer::Accept, window, cx);
    }

    /// The decline chord (Ctrl+Shift+Backspace, Cmd+Backspace) declines the open question, the
    /// remote's included: their questions leave the focus (and Escape) with the shell.
    pub(super) fn dismiss_prompt(
        &mut self,
        _: &DismissPrompt,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.answer_by_key(PromptAnswer::Dismiss, window, cx);
    }

    fn answer_by_key(&mut self, answer: PromptAnswer, window: &mut Window, cx: &mut Context<Self>) {
        if self.prompt.is_none() {
            cx.propagate();
            return;
        }
        self.answer_prompt(answer, window, cx);
    }
}
