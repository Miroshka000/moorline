//! What the view says about its shell: a short label while it starts or reconnects, a bar with
//! one button when it ended or could not start.

use super::{ShellState, TerminalSource, TerminalView};
use crate::display_text::escape_for_display;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Styled, div,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::{ActiveTheme, Sizable, h_flex, v_flex};
use rust_i18n::t;

/// Characters of a start error shown under its headline.
const ERROR_CHARS: usize = 300;

/// The words for a shell state.
#[derive(Debug, Clone, PartialEq, Eq)]
enum StateText {
    /// A short label over the top of the grid.
    Label(String),
    /// A bar at the bottom with one button that starts the shell again.
    Ended {
        message: String,
        detail: String,
        action: String,
    },
}

fn state_text(state: &ShellState, local: bool) -> Option<StateText> {
    let text = match state {
        ShellState::Running => return None,
        ShellState::Starting if local => StateText::Label(t!("state.starting").to_string()),
        ShellState::Starting => StateText::Label(t!("state.connecting").to_string()),
        ShellState::Reconnecting => StateText::Label(t!("state.reconnecting").to_string()),
        ShellState::Exited { code } => StateText::Ended {
            message: match code {
                Some(code) => t!("state.exited_code", code = code).to_string(),
                None => t!("state.exited").to_string(),
            },
            detail: t!("state.reopen_hint").to_string(),
            action: t!("state.reopen").to_string(),
        },
        ShellState::Failed { message } => StateText::Ended {
            message: if local {
                t!("state.failed_local").to_string()
            } else {
                t!("state.failed_host").to_string()
            },
            detail: escape_for_display(message, ERROR_CHARS),
            action: t!("state.retry").to_string(),
        },
    };
    Some(text)
}

impl TerminalView {
    pub(super) fn render_state(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let local = matches!(self.source, TerminalSource::Local { .. });
        match state_text(&self.state, local)? {
            StateText::Label(text) => Some(self.state_label(text, cx)),
            StateText::Ended {
                message,
                detail,
                action,
            } => Some(self.ended_bar(message, detail, action, cx)),
        }
    }

    /// A short status line over the top of the grid.
    fn state_label(&self, text: String, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        div()
            .absolute()
            .top_2()
            .left_2()
            .px_2()
            .py_1()
            .text_xs()
            .bg(theme.popover)
            .text_color(theme.muted_foreground)
            .border_1()
            .border_color(theme.border)
            .rounded(theme.radius)
            .child(text)
            .into_any_element()
    }

    fn ended_bar(
        &self,
        message: String,
        detail: String,
        action: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let reopen = Button::new("terminal-reopen")
            .label(action)
            .small()
            .primary()
            .on_click(cx.listener(|this, _, window, cx| this.reopen(window, cx)));
        v_flex()
            .id("terminal-state")
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .gap_1()
            .px_3()
            .py_2()
            .text_sm()
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .border_t_1()
            .border_color(theme.border)
            .child(div().font_weight(FontWeight::MEDIUM).child(message))
            .child(div().text_color(theme.muted_foreground).child(detail))
            .child(h_flex().pt_1().child(reopen))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_shows_nothing_and_errors_are_escaped() {
        assert_eq!(state_text(&ShellState::Running, true), None);
        assert!(matches!(
            state_text(&ShellState::Reconnecting, false),
            Some(StateText::Label(_))
        ));
        let failed = ShellState::Failed {
            message: "refused\u{202e}".to_owned(),
        };
        let Some(StateText::Ended { detail, .. }) = state_text(&failed, false) else {
            panic!("a failed start offers a retry");
        };
        assert_eq!(detail, "refused\\u{202e}");
    }
}
